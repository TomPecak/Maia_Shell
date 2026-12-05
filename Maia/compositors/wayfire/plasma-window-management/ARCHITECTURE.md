# Architektura wayfire-plasma-window-management

Plugin Wayfire, który wystawia protokół KDE `org_kde_plasma_window_management`, czyli listę
okien i sterowanie nimi dla pasków zadań. Ten sam protokół wystawia KWin, więc klient napisany
dla KWin (pasek Plasmy, `maia-windows-service` z Maia) działa pod Wayfire bez zmian.

```
 maia-windows-service (klient Wayland)            Wayfire (jeden wątek, pętla zdarzeń)
 ───────────────────────────────────              ─────────────────────────────────────────────
 bind org_kde_plasma_window_management ──────►   protocol/manager   kontrola dostępu (raz, przy bind)
                                                        │           pierwszy dozwolony klient: start
            ◄── window_with_uuid(id, uuid) ─────        ▼
 get_window_by_uuid(uuid) ───────────────────►   protocol/window    rekord okna: ostatnio wysłane
            ◄── app_id, pid, title, state,              ▲           właściwości, obiekty klientów
                parent, initial_state                   │
            ◄── title_changed / state_changed ──  wayfire/tracker   sygnały widoków Wayfire
 set_state / close / request_move ... ───────►    (window_controller_t) → window manager Wayfire
```

## Warstwy

| warstwa | katalog | zależy od | odpowiada za |
|---|---|---|---|
| logika | `src/core/` | nic (C++20) | bity stanu ↔ `window_state`, rozbiór `set_state`, polityka dostępu, przycinanie UTF‑8 |
| protokół | `src/protocol/` | libwayland-server, `core` | global, obiekty klientów, kolejność zdarzeń, wersje (`since`), obiekty martwe po zniknięciu okna |
| Wayfire | `src/wayfire/` | API Wayfire 0.10, `protocol` | które okna istnieją, czym są (sygnały), co znaczy żądanie (akcje window managera) |

Warstwa protokołu nie zna Wayfire. Z Wayfire bierze tylko log. Żądania klienta idą przez
interfejs `window_controller_t`, który implementuje `view_window_t`. Logika z `core` jest
sprawdzana testami jednostkowymi bez kompozytora.

## Obiekty i ich czas życia

- **`manager_t`** (jeden na plugin): `wl_global` i lista obiektów `org_kde_plasma_window_management`
  klientów. Każdy obiekt ma flagę `allowed`, ustaloną raz przy `bind`. Licznik dozwolonych
  klientów włącza i wyłącza śledzenie okien:
  - 0 → 1: `hooks.start_tracking()`, czyli tracker tworzy rekordy dla istniejących okien
    i ogłasza je;
  - 1 → 0: `hooks.stop_tracking()`, czyli rekordy znikają, a obiekty okien klientów dostają
    `unmapped`.
- **`window_record_t`** (jeden na okno): ostatnio wysłane wartości (tytuł, app id, pid, stan,
  rodzic, nazwa zasobu X11) i obiekty `org_kde_plasma_window` klientów. Setter wysyła zdarzenie
  tylko wtedy, gdy wartość się zmieniła. Destruktor wysyła `unmapped` i wypisuje się z managera.
- **Obiekt okna klienta** (`window_record_t::resource_t`): wskaźnik na rekord albo `nullptr`, gdy
  okno już zniknęło. Taki „martwy” obiekt przyjmuje żądania i nic nie robi, aż klient wyśle
  `destroy` albo się rozłączy. Tak samo jak w KWin.
- **`view_window_t`** (jeden na widok Wayfire): rekord + połączenia sygnałów widoku. Usuwany
  w `view_unmapped_signal`. Połączenia są zadeklarowane po rekordzie, więc rozłączają się
  pierwsze i żaden sygnał nie trafi w zniszczony rekord.
- **Rodzic okna** jest pamiętany jako uuid, a nie wskaźnik. Przy wysyłaniu `parent_window`
  rekord szuka rodzica w managerze i jego obiektu u tego samego klienta. Zniknięcie rodzica
  nie zostawia wiszącego wskaźnika.

## Przepływy

**Klient się podłącza** (`manager_t::bind`):
1. pid z `wl_client_get_credentials`, plik wykonywalny z `/proc/<pid>/exe` (bez sufiksu
   „ (deleted)”, żeby reinstalacja nie blokowała działającej usługi);
2. `allows(policy, exe)`: ścieżka bezwzględna musi się zgadzać dokładnie, sama nazwa
   z nazwą pliku;
3. klient niedozwolony dostaje obiekt, który nigdy nie ogłasza okien (programy wiążące
   wszystkie globale, np. `wayland-info`, działają dalej), plus ostrzeżenie w logu;
4. klient dozwolony: pierwszy uruchamia śledzenie (ogłoszenie trafia też do niego), następny
   dostaje listę istniejących okien; potem `show_desktop_changed(disabled)`, a dla wersji
   12–16 kolejność stosu.

**Okno się pojawia** (`view_mapped_signal` na core): `view_window_t` czyta tytuł, app id, pid
(dla Xwayland pid procesu okna, nie Xwaylanda) i stan, potem `manager.announce()` wysyła
`window_with_uuid`. Klient prosi `get_window_by_uuid`, a rekord wysyła stan początkowy
w kolejności KWin: app id, pid, tytuł, stan, rodzic, nazwa zasobu, `initial_state`.

**Zmiana:** sygnał widoku → `update_state()` liczy bity (`to_flags`) → `set_state()` wysyła je
tylko przy różnicy. Obserwowane sygnały:
- tytuł, app id, minimalizacja, aktywacja, kafelkowanie (maksymalizacja), pełny ekran, sticky,
  rodzic, wskazówki (pilność);
- `wm_actions_above_changed_signal` na wyjściach (jedno połączenie podpięte do wszystkich).

**Żądanie** (`set_state(flags, state)` → `parse_set_state` → `view_window_t::set_state`):

| flaga | Wayfire |
|---|---|
| fullscreen | `default_wm->fullscreen_request(view, output, v)` |
| maximized | `default_wm->tile_request(view, v ? TILED_EDGES_ALL : 0)` |
| keep_above | sygnał `wm_actions_set_above_state_signal` na wyjściu (wykonuje wm-actions) |
| on_all_desktops | `view->set_sticky(v)` |
| minimized | `default_wm->minimize_request(view, v)` |
| active | `default_wm->focus_request(view)`: przywraca zminimalizowane i przełącza obszar roboczy |

Minimalizacja i aktywacja idą na końcu, więc „przywróć i aktywuj” w jednym żądaniu kończy się
aktywnym oknem. Każde żądanie sprawdza najpierw, czy widok jest zmapowany i ma wyjście (okno
mogło zniknąć, zanim żądanie dotarło). `close` → `view->close()`, `request_move` / `request_resize`
→ `move_request` / `resize_request` (pluginy move i resize), `send_to_output` →
`move_view_to_output`, `set_minimized_geometry` → `set_minimize_hint` (cel animacji
minimalizacji, jak w foreign-toplevel).

## Lekkość

- Brak timerów i odpytywania. Kod działa tylko w reakcji na sygnał Wayfire albo na żądanie
  klienta.
- **Geometria nie jest obserwowana** (`view_geometry_changed_signal` nie jest podłączony), więc
  przeciąganie i zmiana rozmiaru okna nie kosztują nic. Test integracyjny sprawdza, że podczas
  przeciągania klient nie dostaje żadnego zdarzenia.
- Bez dozwolonego klienta nie ma ani rekordów, ani połączeń sygnałów.
- Wysyłanie zdarzeń to buforowanie libwayland, bez blokowania. Kontrola dostępu to jeden
  `readlink` na procfs, raz na klienta.
- Kolejność stosu (`WSET_SORT_STACKING`, według Wayfire „może być wolne”) jest liczona tylko
  na żądanie klienta, nigdy przy zmianie stosu.
- Napisy od aplikacji są przycinane do 2048 bajtów na granicy znaku UTF‑8. Komunikat Wayland
  ma najwyżej 4096 bajtów, a dłuższy zrywa połączenie klienta.

## Wersje protokołu

Plugin ogłasza wersję 17: od niej protokół wymaga klientów, a nic powyżej nie jest potrzebne.
`maia-windows-service` przyjmuje 13–18, więc wiąże 17. Klienci starsi (od 1) dostają `window`
zamiast `window_with_uuid`, a zdarzenia z polem `since` wyższym niż ich wersja są pomijane.
Test integracyjny sprawdza też klienta w wersji 13.

## Czego nie ma (wersja 1) i dlaczego

| | powód | gdyby było potrzebne |
|---|---|---|
| geometria (`geometry`, `client_geometry`) | koszt przy każdej klatce przeciągania, żaden frontend Maia jej nie używa | wysyłać tylko przy zmianie wyjścia albo z ograniczeniem częstotliwości |
| ikony bitmapowe (`icon_changed`, `get_icon`) | format to `QIcon` przez `QDataStream`, czyli Qt; ikony i tak są z plików `.desktop` | zapisać PNG w formacie `QDataStream` (prosty) dla okien Xwayland z `_NET_WM_ICON` |
| pulpity wirtualne, aktywności | obszary robocze Wayfire to siatka na wyjście, inny model | osobny protokół `org_kde_plasma_virtual_desktop_management` |
| show desktop | w Wayfire to aktywator wm-actions, bez API dla klienta | sygnał do wm-actions (w nowszym Wayfire) |
| `stacking_order_changed_2` | wymagałoby obserwacji każdej zmiany stosu | podpiąć się pod zmiany warstw sceny |

## Testy

- `tests/test-core.cpp` (`meson test`): mapowanie stanów, `set_state`, polityka dostępu
  (nazwa / ścieżka / wyłączona), `/proc/self/exe`, przycinanie UTF‑8.
- `tests/integration/run.py`: headless Wayfire + plugin z `build/` + okna foot +
  `pwm-probe` (klient protokołu, który wypisuje zdarzenia jako JSON i przyjmuje polecenia na
  stdin). IPC Wayfire (ipc-rules) służy za wzorzec tego, co naprawdę się stało. Sprawdza:
  - listę, właściwości, zmianę tytułu, aktywność i kolejność stosu;
  - wszystkie akcje w obie strony;
  - przesuwanie i zmianę rozmiaru;
  - brak zdarzeń przy przeciąganiu, `get_icon`, nieznany uuid;
  - klienta wersji 13;
  - kontrolę dostępu (inna nazwa programu, przełączenie `check_permissions` na żywo);
  - zamykanie okien oraz klientów odchodzących i przychodzących.
- `tests/integration/maia.py`: to samo środowisko z prawdziwym `maia-windows-service` i QML-owym
  `TasksModel` z `Maia.Windows` (offscreen): lista, minimalizacja, aktywacja, maksymalizacja,
  zawsze na wierzchu, pełny ekran i zamknięcie wywołane z QML i potwierdzone przez IPC Wayfire.
