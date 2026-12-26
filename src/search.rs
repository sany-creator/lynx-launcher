use lynx_host::WindowInput;
use pinyin::ToPinyin;
use std::cmp::Reverse;

pub const ROWS: usize = 9;
pub const ROW_HEIGHT: f64 = 38.0;

pub struct Entry {
    name: String,
    aliases: Vec<String>,
    launches: u64,
}

impl Entry {
    pub fn new(name: &str, launches: u64) -> Self {
        let name = name.to_lowercase();
        let mut full = String::new();
        let mut initials = String::new();
        for c in name.chars() {
            if let Some(syllable) = c.to_pinyin() {
                full.push_str(syllable.plain());
                initials.extend(syllable.plain().chars().next());
            } else {
                full.push(c);
                initials.push(c);
            }
        }
        let aliases = if full == name {
            vec![]
        } else {
            vec![full, initials]
        };
        Self {
            name,
            aliases,
            launches,
        }
    }

    fn rank(&self, query: &str) -> Option<u8> {
        if query.is_empty() {
            return Some(0);
        }
        std::iter::once(&self.name)
            .chain(&self.aliases)
            .filter_map(|text| {
                if text == query {
                    Some(0)
                } else if text.starts_with(query) {
                    Some(1)
                } else if text.contains(query) {
                    Some(2)
                } else {
                    let mut chars = text.chars();
                    query.chars().all(|q| chars.any(|c| c == q)).then_some(3)
                }
            })
            .min()
    }
}

#[derive(Default)]
pub struct Search {
    pub query: String,
    pub generation: u64,
    pub composing: bool,
    pub matches: Vec<usize>,
    cursor: usize,
    pub failed: bool,
}

impl Search {
    pub fn new(names: &[Entry]) -> Self {
        let mut state = Self::default();
        state.filter(names);
        state
    }

    pub fn selected(&self) -> Option<usize> {
        self.matches.get(self.cursor).copied()
    }

    pub fn hover(&mut self, index: usize) {
        if let Some(pos) = self.matches.iter().position(|&i| i == index) {
            self.cursor = pos;
            self.failed = false;
        }
    }

    /// Returns the target `scrollTop` needed to keep the selected row fully visible,
    /// or `None` if it is already within the visible viewport.
    pub fn scroll_target(&self, scroll_top: f64) -> Option<f64> {
        if self.matches.is_empty() {
            return (scroll_top > 0.0).then_some(0.0);
        }
        let viewport = ROWS as f64 * ROW_HEIGHT;
        let max_scroll = (self.matches.len().saturating_sub(ROWS) as f64) * ROW_HEIGHT;
        let row_top = self.cursor as f64 * ROW_HEIGHT;
        let row_bottom = row_top + ROW_HEIGHT;
        if row_top < scroll_top {
            Some(row_top.clamp(0.0, max_scroll))
        } else if row_bottom > scroll_top + viewport {
            Some((row_bottom - viewport).clamp(0.0, max_scroll))
        } else {
            None
        }
    }

    fn filter(&mut self, names: &[Entry]) {
        let query = self.query.trim().to_lowercase();
        let mut ranked: Vec<_> = names
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| {
                Some((entry.rank(&query)?, Reverse(entry.launches), &entry.name, i))
            })
            .collect();
        ranked.sort_unstable();
        self.matches = ranked.into_iter().map(|(_, _, _, i)| i).collect();
        self.cursor = 0;
    }

    pub fn escape(&mut self, names: &[Entry]) -> bool {
        if self.composing {
            return false;
        }
        if self.query.is_empty() {
            return true;
        }
        self.generation += 1;
        self.set_query(String::new(), names);
        false
    }

    pub fn set_query(&mut self, query: String, names: &[Entry]) {
        if self.query != query {
            self.query = query;
            self.failed = false;
            self.filter(names);
        }
    }

    /// Updates search state from a host input event.
    /// Returns `true` when keyboard navigation changed or targeted the selection cursor.
    pub fn update(&mut self, event: WindowInput) -> bool {
        if let WindowInput::Preedit(text) = event {
            self.composing = !text.is_empty();
            return false;
        }
        if self.composing {
            return false;
        }
        let delta = match event {
            WindowInput::Down | WindowInput::Ctrl('n') => 1,
            WindowInput::Up | WindowInput::Ctrl('p') => -1,
            _ => return false,
        };
        self.failed = false;
        self.cursor = self
            .cursor
            .saturating_add_signed(delta)
            .min(self.matches.len().saturating_sub(1));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use WindowInput::*;

    #[test]
    fn escape_respects_composition_then_clears_then_closes() {
        let names = [Entry::new("终端", 1), Entry::new("Code", 0)];
        let mut s = Search::new(&names);
        s.set_query("code".into(), &names);
        s.update(Preedit("zh".into()));
        assert!(!s.escape(&names));
        assert_eq!(s.query, "code");
        s.update(Preedit(String::new()));
        assert!(!s.escape(&names));
        assert_eq!(s.query, "");
        assert_eq!(s.selected(), Some(0));
        assert!(s.escape(&names));
    }

    #[test]
    fn prefix_precedes_substring_after_replacing_query() {
        let names = ["a code", "code editor", "终端"].map(|name| Entry::new(name, 0));
        let mut search = Search::new(&names);
        search.set_query(" Code ".into(), &names);
        assert_eq!(search.matches, [1, 0]);
        search.set_query("文".into(), &names);
        assert_eq!(search.selected(), None);
        search.set_query("code".into(), &names);
        assert_eq!(search.selected(), Some(1));
    }

    #[test]
    fn control_navigation_and_ime_composition_do_not_insert_shortcut_letters() {
        let names = ["abc", "终端"].map(|name| Entry::new(name, 0));
        let mut search = Search::new(&names);
        search.update(Ctrl('n'));
        assert_eq!(search.selected(), Some(1));
        search.update(Ctrl('p'));
        assert_eq!(search.selected(), Some(0));
        search.update(Preedit("zhong".into()));
        search.update(Ctrl('n'));
        assert_eq!(search.selected(), Some(0));
        assert_eq!(search.query, "");
        search.set_query("终".into(), &names);
        search.update(Preedit(String::new()));
        assert_eq!(search.query, "终");
        assert!(!search.composing);
        assert_eq!(search.selected(), Some(1));
    }

    #[test]
    fn scroll_target_keeps_selected_row_in_viewport() {
        let names: Vec<_> = (0..12).map(|i| Entry::new(&format!("{i:02}"), 0)).collect();
        let mut search = Search::new(&names);
        assert_eq!(search.scroll_target(0.0), None);
        for _ in 0..8 {
            assert!(search.update(Down));
        }
        // Row 8 is the 9th visible row at scroll_top 0.0 -> still visible.
        assert_eq!(search.selected(), Some(8));
        assert_eq!(search.scroll_target(0.0), None);
        // Moving to row 9 requires scrolling down by one row.
        assert!(search.update(Down));
        assert_eq!(search.selected(), Some(9));
        assert_eq!(search.scroll_target(0.0), Some(ROW_HEIGHT));
        // Already scrolled past row 9 when user scrolled down to row 2..10.
        assert_eq!(search.scroll_target(ROW_HEIGHT), None);
        // Hovering row 0 while scrolled down and pressing Up keeps target at 0.0.
        search.hover(0);
        assert_eq!(search.scroll_target(ROW_HEIGHT * 2.0), Some(0.0));
    }

    #[test]
    fn hover_selects_any_matching_result() {
        let names: Vec<_> = (0..12)
            .rev()
            .map(|i| Entry::new(&format!("{i:02}"), 0))
            .collect();
        let mut search = Search::new(&names);
        search.hover(7);
        assert_eq!(search.selected(), Some(7));
        search.update(Down);
        assert_eq!(search.selected(), Some(6));
        search.hover(999);
        assert_eq!(search.selected(), Some(6));
    }

    #[test]
    fn selection_clamps_and_resets_on_query_change() {
        let names: Vec<_> = (0..10).map(|i| Entry::new(&i.to_string(), 0)).collect();
        let mut search = Search::new(&names);
        search.update(Up);
        assert_eq!(search.cursor, 0);
        for _ in 0..10 {
            search.update(Down);
        }
        assert_eq!(search.cursor, 9);
        assert_eq!(search.scroll_target(0.0), Some(ROW_HEIGHT));
        search.set_query("5".into(), &names);
        assert_eq!(search.selected(), Some(5));
        assert_eq!(search.scroll_target(ROW_HEIGHT), Some(0.0));
    }

    #[test]
    fn matching_uses_chinese_pinyin_initials_and_ordered_characters() {
        let names = ["终端模拟器", "Visual Studio Code"].map(|name| Entry::new(name, 0));
        for (query, expected) in [("终模", 0), ("zhongduan", 0), ("ZDMNQ", 0), ("vsc", 1)] {
            let mut search = Search::new(&names);
            search.set_query(query.into(), &names);
            assert_eq!(search.matches, [expected], "{query}");
        }
        let mut search = Search::new(&names);
        search.set_query("模终".into(), &names);
        assert!(search.matches.is_empty());
    }

    #[test]
    fn frequency_orders_the_default_list_and_breaks_match_ties() {
        let names = [
            Entry::new("Code", 0),
            Entry::new("Code A", 1),
            Entry::new("Code B", 2),
            Entry::new("XCode", 10),
        ];
        let mut search = Search::new(&names);
        assert_eq!(search.matches, [3, 2, 1, 0]);
        search.set_query("code".into(), &names);
        assert_eq!(search.matches, [0, 2, 1, 3]);
    }
}
