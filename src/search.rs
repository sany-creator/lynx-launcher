use lynx_host::WindowInput;

pub const ROWS: usize = 6;

#[derive(Default)]
pub struct Search {
    pub query: String,
    pub preedit: String,
    pub matches: Vec<usize>,
    pub cursor: usize,
    pub first: usize,
    pub failed: bool,
    scroll: f64,
}

impl Search {
    pub fn new(names: &[String]) -> Self {
        let mut state = Self::default();
        state.filter(names);
        state
    }

    pub fn selected(&self) -> Option<usize> {
        self.matches.get(self.cursor).copied()
    }

    fn filter(&mut self, names: &[String]) {
        let query = self.query.trim().to_lowercase();
        self.matches = (0..names.len())
            .filter(|&i| names[i].contains(&query))
            .collect();
        self.matches
            .sort_by_key(|&i| (!names[i].starts_with(&query), &names[i]));
        self.first = 0;
        self.cursor = 0;
        self.scroll = 0.0;
    }

    pub fn update(&mut self, event: WindowInput, names: &[String]) {
        if let WindowInput::Preedit(text) = event {
            self.preedit = text;
            return;
        }
        if !self.preedit.is_empty() && !matches!(event, WindowInput::Text(_)) {
            return;
        }
        self.failed = false;
        let delta = match event {
            WindowInput::Text(text) => {
                self.preedit.clear();
                self.query.push_str(&text);
                return self.filter(names);
            }
            WindowInput::Backspace => {
                self.query.pop();
                return self.filter(names);
            }
            WindowInput::Down | WindowInput::Ctrl('n') => 1,
            WindowInput::Up | WindowInput::Ctrl('p') => -1,
            WindowInput::Scroll(y) => {
                self.scroll += y;
                let steps = (self.scroll / 10.0).trunc() as isize;
                self.scroll %= 10.0;
                steps
            }
            _ => return,
        };
        self.cursor = self
            .cursor
            .saturating_add_signed(delta)
            .min(self.matches.len().saturating_sub(1));
        self.first = self
            .first
            .clamp(self.cursor.saturating_sub(ROWS - 1), self.cursor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use WindowInput::*;

    #[test]
    fn prefix_precedes_substring_and_backspace_removes_unicode() {
        let names = ["a code", "code editor", "终端"].map(String::from);
        let mut search = Search::new(&names);
        search.update(Text(" Code ".into()), &names);
        assert_eq!(search.matches, [1, 0]);
        search.update(Text("文".into()), &names);
        assert_eq!(search.selected(), None);
        search.update(Backspace, &names);
        assert_eq!(search.selected(), Some(1));
    }

    #[test]
    fn control_navigation_and_ime_composition_do_not_insert_shortcut_letters() {
        let names = ["abc", "终端"].map(String::from);
        let mut search = Search::new(&names);
        search.update(Ctrl('n'), &names);
        assert_eq!(search.selected(), Some(1));
        search.update(Ctrl('p'), &names);
        assert_eq!(search.selected(), Some(0));
        search.update(Preedit("zhong".into()), &names);
        search.update(Ctrl('n'), &names);
        assert_eq!(search.selected(), Some(0));
        assert_eq!(search.query, "");
        search.update(Text("终".into()), &names);
        assert_eq!(search.query, "终");
        assert!(search.preedit.is_empty());
        assert_eq!(search.selected(), Some(1));
    }

    #[test]
    fn selection_stays_visible_and_resets_on_query_change() {
        let names: Vec<_> = (0..9).map(|i| i.to_string()).collect();
        let mut search = Search::new(&names);
        search.update(Up, &names);
        assert_eq!(search.cursor, 0);
        for _ in 0..10 {
            search.update(Down, &names);
        }
        assert_eq!((search.cursor, search.first), (8, 3));
        search.update(Scroll(-4.0), &names);
        search.update(Scroll(-6.0), &names);
        assert_eq!(search.cursor, 7);
        search.update(Text("5".into()), &names);
        assert_eq!((search.selected(), search.first), (Some(5), 0));
    }
}
