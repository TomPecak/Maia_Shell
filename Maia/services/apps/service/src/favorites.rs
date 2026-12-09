//! The user's favourite applications: desktop entry ids in the user's order, one list for every
//! shell, kept in the service's own settings (settings.rs: `"favorites"` of
//! `maia-apps-service.json`).
//!
//! An id of an application that is not installed (any more) stays: it is a favourite again when
//! the application comes back. The shells show only the installed ones.

/// `app` before `before` ("" or not in the list: at the end); already there: moved
pub fn insert(list: &[String], app: &str, before: &str) -> Vec<String> {
    let mut out: Vec<String> = list.iter().filter(|a| *a != app).cloned().collect();
    let at = out.iter().position(|a| a == before).unwrap_or(out.len());
    out.insert(at, app.to_string());
    out
}

pub fn remove(list: &[String], app: &str) -> Vec<String> {
    list.iter().filter(|a| *a != app).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_moving_removing() {
        let list: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(insert(&list, "d", ""), ["a", "b", "c", "d"]);
        assert_eq!(insert(&list, "d", "b"), ["a", "d", "b", "c"]);
        // Already one: moved
        assert_eq!(insert(&list, "c", "a"), ["c", "a", "b"]);
        assert_eq!(insert(&list, "a", "none"), ["b", "c", "a"]);
        assert_eq!(remove(&list, "b"), ["a", "c"]);
    }
}
