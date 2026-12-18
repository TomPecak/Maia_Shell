//! What the service decides, without the compositor or the clients (tested on its own).
//!
//! When the screens change, the set they make decides the layout: a remembered one for a set seen
//! before (the one the user chose), the default one for a new set (layout.rs). It is applied only
//! when the screens are not already so (no flicker at every start). The primary screen is the
//! layout's. A layout the user applies is remembered for the set.
//!
//! A compositor that remembers the layouts itself (KWin) is left to do so: the screens are shown as
//! it arranges them, its primary screen is the primary one, and a layout the user applies goes to
//! it without being stored here.

use crate::backend::BackendInfo;
use crate::layout::{self, Layout};
use crate::model::{Output, set_of};
use crate::store::Store;

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub available: bool,
    pub backend: String,
    pub can_configure: bool,
    /// Ordered left to right, then top to bottom
    pub outputs: Vec<Output>,
    pub primary: String,
    pub remembered: bool,
}

pub struct Displays {
    state: State,
    /// The compositor remembers the layouts (BackendInfo::compositor_remembers)
    compositor_remembers: bool,
    store: Store,
    set: Vec<String>,
    /// The layout of the current set (remembered or default)
    target: Layout,
}

impl Displays {
    pub fn new(backend: &BackendInfo, store: Store) -> Displays {
        Displays {
            state: State {
                available: false,
                backend: backend.name.clone(),
                can_configure: backend.can_configure,
                outputs: Vec::new(),
                primary: String::new(),
                remembered: false,
            },
            compositor_remembers: backend.compositor_remembers,
            store,
            set: Vec::new(),
            target: Layout::default(),
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn set_available(&mut self, available: bool) {
        self.state.available = available;
    }

    /// The screens changed (`primary`: the compositor's, if it has one). Returns the layout to
    /// apply, if the screens are not so already.
    pub fn outputs_changed(&mut self, mut outputs: Vec<Output>, primary: Option<String>) -> Option<Layout> {
        outputs.sort_by_key(|o| (!o.enabled, o.x, o.y, o.name.clone()));
        self.state.available = true;
        if self.compositor_remembers {
            // As the compositor has them; its primary screen, else the first one that is on
            let primary = primary
                .filter(|id| outputs.iter().any(|o| o.enabled && o.id == *id))
                .or_else(|| outputs.iter().find(|o| o.enabled).map(|o| o.id.clone()))
                .unwrap_or_default();
            self.set = set_of(&outputs);
            self.target = layout::current_layout(&outputs, &primary);
            self.state.primary = primary;
            self.state.remembered = true;
            self.state.outputs = outputs;
            return None;
        }
        let set = set_of(&outputs);
        if set != self.set {
            self.set = set;
            let remembered = self.store.get(&self.set).and_then(|l| layout::fitted(l, &outputs));
            self.state.remembered = remembered.is_some();
            self.target = remembered.unwrap_or_else(|| layout::default_layout(&outputs));
        }
        self.state.primary = self.target.primary.clone();
        self.state.outputs = outputs;
        if !self.state.can_configure || self.state.outputs.is_empty() {
            return None;
        }
        (!self.matches_target()).then(|| self.target.clone())
    }

    /// The screens are as the target layout wants them
    fn matches_target(&self) -> bool {
        let now = layout::current_layout(&self.state.outputs, &self.target.primary);
        self.target.outputs.iter().all(|(id, want)| {
            now.outputs.get(id).is_some_and(|have| {
                have.enabled == want.enabled
                    && (!want.enabled
                        || (have.x == want.x
                            && have.y == want.y
                            && (have.scale - want.scale).abs() < 0.001
                            && have.transform == want.transform
                            && have.width == want.width
                            && have.height == want.height
                            && (want.refresh == 0 || have.refresh == want.refresh)))
            })
        })
    }

    /// A layout a client wants: checked, its positions from 0,0
    pub fn check(&self, layout: Layout) -> Result<Layout, String> {
        let layout = layout::normalized(layout);
        layout::validate(&layout, &self.state.outputs)?;
        Ok(layout)
    }

    /// The compositor took a layout the user chose: it is the set's from now on (remembered here,
    /// or by the compositor itself)
    pub fn applied(&mut self, layout: Layout) {
        self.target = layout.clone();
        self.state.primary = layout.primary.clone();
        self.state.remembered = true;
        if !self.compositor_remembers {
            self.store.put(self.set.clone(), layout);
        }
    }

    /// Makes a screen the primary one. Returns the layout the compositor has to take for it (one
    /// that keeps the order itself: KWin), or None when it is the service's alone (done here).
    pub fn set_primary(&mut self, id: &str) -> Result<Option<Layout>, String> {
        let output = self.state.outputs.iter().find(|o| o.id == id).ok_or_else(|| format!("no screen “{id}”"))?;
        if !output.enabled {
            return Err("the primary screen has to be on".into());
        }
        if self.compositor_remembers {
            return Ok(Some(layout::current_layout(&self.state.outputs, id)));
        }
        let mut layout = if self.state.remembered {
            self.target.clone()
        } else {
            layout::current_layout(&self.state.outputs, id)
        };
        layout.primary = id.to_string();
        self.applied(layout);
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Mode;

    fn wlr() -> BackendInfo {
        BackendInfo { name: "wlr".into(), can_configure: true, compositor_remembers: false }
    }
    fn kde() -> BackendInfo {
        BackendInfo { name: "kde".into(), can_configure: true, compositor_remembers: true }
    }
    fn mode(width: u32, height: u32) -> Mode {
        Mode { width, height, refresh: 60000, preferred: true }
    }
    fn laptop() -> Output {
        let mut o = Output::new("eDP-1", "BOE", "0x0A7C", "");
        (o.physical_width, o.physical_height) = (310, 170);
        o.modes = vec![mode(1920, 1080)];
        o.current_mode = Some(0);
        o
    }
    fn dell() -> Output {
        let mut o = Output::new("DP-1", "Dell Inc.", "DELL U2725QE", "29JM934");
        (o.physical_width, o.physical_height) = (600, 340);
        o.modes = vec![mode(3840, 2160)];
        o.current_mode = Some(0);
        o.x = 1920;
        o
    }
    /// The screens as the compositor reports them after a layout was applied
    fn as_applied(outputs: &[Output], layout: &Layout) -> Vec<Output> {
        outputs
            .iter()
            .map(|o| {
                let c = &layout.outputs[&o.id];
                let mut o = o.clone();
                o.enabled = c.enabled;
                o.x = c.x;
                o.y = c.y;
                o.scale = c.scale;
                o.transform = c.transform;
                o
            })
            .collect()
    }

    #[test]
    fn a_new_set_gets_the_default_once() {
        let mut displays = Displays::new(&wlr(), Store::in_memory());
        let screens = vec![laptop(), dell()];
        let layout = displays.outputs_changed(screens.clone(), None).expect("the default is applied");
        assert_eq!(displays.state().primary, dell().id);
        assert!(!displays.state().remembered);
        // The compositor did it: nothing more to apply
        assert_eq!(displays.outputs_changed(as_applied(&screens, &layout), None), None);
        // Ordered by position: the Dell (0,0) first
        assert_eq!(displays.state().outputs[0].id, dell().id);
    }

    #[test]
    fn a_set_seen_before_gets_what_the_user_chose() {
        let mut displays = Displays::new(&wlr(), Store::in_memory());
        let screens = vec![laptop(), dell()];
        let default = displays.outputs_changed(screens.clone(), None).unwrap();
        // The user puts the laptop on the left and makes it primary
        let mut chosen = default.clone();
        chosen.primary = laptop().id;
        chosen.outputs.get_mut(&laptop().id).unwrap().x = 0;
        chosen.outputs.get_mut(&dell().id).unwrap().x = 1920;
        let chosen = displays.check(chosen).unwrap();
        displays.applied(chosen.clone());
        assert!(displays.state().remembered);

        // The monitor is unplugged: the laptop alone, the default of that set
        let alone = displays.outputs_changed(vec![laptop()], None);
        assert_eq!(displays.state().primary, laptop().id);
        assert!(alone.is_none() || alone.unwrap().outputs.len() == 1);

        // Plugged in again: the user's layout comes back
        let again = displays.outputs_changed(screens.clone(), None).expect("the remembered layout is applied");
        assert_eq!(again, chosen);
        assert_eq!(displays.state().primary, laptop().id);
        assert!(displays.state().remembered);
    }

    #[test]
    fn nothing_is_applied_when_the_compositor_cannot_be_configured() {
        let mut displays = Displays::new(&BackendInfo::none(), Store::in_memory());
        assert_eq!(displays.outputs_changed(vec![laptop(), dell()], None), None);
        assert_eq!(displays.state().primary, dell().id);
    }

    #[test]
    fn a_compositor_that_remembers_is_left_to_do_so() {
        let mut displays = Displays::new(&kde(), Store::in_memory());
        // The laptop on the left, primary: shown so, nothing applied
        let mut screens = vec![dell(), laptop()];
        assert_eq!(displays.outputs_changed(screens.clone(), Some(laptop().id)), None);
        assert_eq!(displays.state().primary, laptop().id);
        assert_eq!(displays.state().outputs[0].id, laptop().id);
        assert!(displays.state().remembered);
        // Its primary screen turned off: the first one that is on
        screens[1].enabled = false;
        assert_eq!(displays.outputs_changed(screens.clone(), Some(laptop().id)), None);
        assert_eq!(displays.state().primary, dell().id);
        screens[1].enabled = true;
        displays.outputs_changed(screens.clone(), Some(laptop().id));

        // The primary screen goes to the compositor as a layout of the screens as they are
        let layout = displays.set_primary(&dell().id).unwrap().expect("a layout for the compositor");
        assert_eq!(layout.primary, dell().id);
        assert_eq!(layout.outputs[&laptop().id].x, 0);
        assert_eq!(layout.outputs[&dell().id].x, 1920);
        assert!(displays.set_primary("nope").is_err());
        // Taken: nothing stored here
        displays.applied(layout);
        assert_eq!(displays.state().primary, dell().id);
        assert!(displays.store.get(&set_of(&screens)).is_none());
    }

    #[test]
    fn layouts_are_checked() {
        let mut displays = Displays::new(&wlr(), Store::in_memory());
        let default = displays.outputs_changed(vec![laptop(), dell()], None).unwrap();
        let mut off = default.clone();
        off.outputs.values_mut().for_each(|c| c.enabled = false);
        assert!(displays.check(off).is_err());
        // Positions start at 0,0
        let mut shifted = default.clone();
        shifted.outputs.values_mut().for_each(|c| c.x += 100);
        assert_eq!(displays.check(shifted).unwrap().outputs[&dell().id].x, 0);
    }

    #[test]
    fn the_primary_screen_is_chosen_and_remembered() {
        let mut displays = Displays::new(&wlr(), Store::in_memory());
        let screens = vec![laptop(), dell()];
        let layout = displays.outputs_changed(screens.clone(), None).unwrap();
        displays.outputs_changed(as_applied(&screens, &layout), None);
        assert_eq!(displays.set_primary(&laptop().id).unwrap(), None);
        assert_eq!(displays.state().primary, laptop().id);
        assert!(displays.state().remembered);
        assert!(displays.set_primary("nope").is_err());
        // Back after unplugging: still the laptop
        displays.outputs_changed(vec![laptop()], None);
        displays.outputs_changed(as_applied(&screens, &layout), None);
        assert_eq!(displays.state().primary, laptop().id);
    }
}
