//! The folders on the left of the file explorer: a list whose folders can be opened in place.

use crate::config::App;
use std::collections::HashMap;

/// The opened folders and what is in them, by their path in small letters.
#[derive(Debug, Default)]
pub struct Tree {
    open: HashMap<String, Option<Vec<App>>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub app: App,
    /// 0 for the places themselves.
    pub depth: usize,
    /// Whether it is opened. `None` when there is nothing to open.
    pub opened: Option<bool>,
    /// The first of the drives, which have a heading of their own.
    pub first_drive: bool,
}

impl Tree {
    /// Opens or closes a folder. Returns whether its folders have to be read now.
    pub fn toggle(&mut self, path: &str) -> bool {
        let key = path.to_lowercase();
        if self.open.remove(&key).is_some() {
            return false;
        }
        self.open.insert(key, None);
        true
    }

    /// The folders in `path` were read. It may have been closed in the meantime.
    pub fn fill(&mut self, path: &str, folders: Vec<App>) {
        if let Some(inside) = self.open.get_mut(&path.to_lowercase()) {
            *inside = Some(folders);
        }
    }

    pub fn opened(&self) -> Vec<String> {
        self.open.keys().cloned().collect()
    }

    /// Everything that can be seen, from top to bottom. The places from `drives` on are drives.
    pub fn rows(&self, places: &[App], drives: usize) -> Vec<Row> {
        let mut out = Vec::new();
        for (i, place) in places.iter().enumerate() {
            let from = out.len();
            self.add(&mut out, place, 0);
            out[from].first_drive = i == drives;
        }
        out
    }

    fn add(&self, out: &mut Vec<Row>, app: &App, depth: usize) {
        let inside = self.open.get(&app.target.to_lowercase());
        // Places like the recycle bin have no path, and nothing to open here.
        let is_folder = !app.target.starts_with("::") && !app.target.starts_with("shell:");
        let empty = matches!(inside, Some(Some(folders)) if folders.is_empty());
        let opened = (is_folder && !empty).then_some(inside.is_some());
        out.push(Row { app: app.clone(), depth, opened, first_drive: false });
        // A link that leads back to where it is would never end.
        if depth < 20
            && let Some(Some(folders)) = inside
        {
            folders.iter().for_each(|f| self.add(out, f, depth + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(path: &str) -> App {
        App { name: path.rsplit('\\').find(|p| !p.is_empty()).unwrap_or(path).into(), target: path.into() }
    }

    fn seen(tree: &Tree) -> Vec<String> {
        let rows = tree.rows(&[app("C:\\Music"), app("::{bin}"), app("C:\\")], 2);
        rows.iter()
            .map(|r| {
                let sign = r.opened.map_or("", |o| if o { "v" } else { ">" });
                format!("{}{sign}{}{}", " ".repeat(r.depth), r.app.name, if r.first_drive { " (drive)" } else { "" })
            })
            .collect()
    }

    #[test]
    fn opens_and_closes() {
        let mut tree = Tree::default();
        assert_eq!(seen(&tree), [">Music", "::{bin}", ">C: (drive)"]);
        assert!(tree.toggle("C:\\"));
        assert_eq!(seen(&tree), [">Music", "::{bin}", "vC: (drive)"]); // still being read
        tree.fill("C:\\", vec![app("C:\\Music"), app("C:\\Work")]);
        assert_eq!(seen(&tree), [">Music", "::{bin}", "vC: (drive)", " >Music", " >Work"]);
        assert!(tree.toggle("c:\\work"));
        tree.fill("C:\\Work", vec![]);
        assert_eq!(seen(&tree), [">Music", "::{bin}", "vC: (drive)", " >Music", " Work"]);
        assert!(!tree.toggle("C:\\"));
        tree.fill("C:\\", vec![app("C:\\Late")]); // closed before the answer came
        assert_eq!(seen(&tree), [">Music", "::{bin}", ">C: (drive)"]);
    }

    #[test]
    fn a_folder_inside_itself_ends() {
        let mut tree = Tree::default();
        tree.toggle("C:\\");
        tree.fill("C:\\", vec![app("C:\\")]);
        assert_eq!(tree.rows(&[app("C:\\")], 0).len(), 21);
    }
}
