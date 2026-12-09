Wytyczne odnośnie kodu:
- kod nastawiony na asynchroniczność i zdarzeniowy
- unikanie pollingu i blokujacego kodu

- trzymanie sie profesjonalnej architektury, kod ma bys łatwy w rozbudowie i elastyczny

- kod ma byś nastawiony na maksymalna płynność UI, ma nie być w nim wąskich gardeł które moga powodować mikroprzyciecia UI

Qt/Q ML
- w kodzie Qt/C++ implmeentuj modele danych i stan, a w plikach QML jedynie wygląd. Czyli C++ to dostawca danych, QML dostawcaa wyglądu.

RUST
- w kodzie Rust unikanie bloków Unsafe

- rób testy, jednostkowe, integracyjne i wszystkie ktore uwazasz za konieczne, zeby sprawdzic dzialanie
