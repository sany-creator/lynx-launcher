use lynx_host::WindowInput;
use pinyin::ToPinyin;
use std::cmp::Reverse;

pub const ROWS: usize = 9;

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
    pub first: usize,
    pub failed: bool,
    scroll: f64,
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
        if let Some(row) = self.matches[self.first..]
            .iter()
            .take(ROWS)
            .position(|&i| i == index)
        {
            self.cursor = self.first + row;
            self.scroll = 0.0;
            self.failed = false;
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
        self.first = 0;
        self.cursor = 0;
        self.scroll = 0.0;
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

    pub fn update(&mut self, event: WindowInput) {
        if let WindowInput::Preedit(text) = event {
            self.composing = !text.is_empty();
            return;
        }
        if self.composing {
            return;
        }
        let delta = match event {
            WindowInput::Down | WindowInput::Ctrl('n') => 1,
            WindowInput::Up | WindowInput::Ctrl('p') => -1,
            WindowInput::Scroll(y) => {
                self.scroll += y;
                let steps = (self.scroll / 10.0).trunc() as isize;
                self.scroll %= 10.0;
                // Scroll the list under the pointer, keeping the same row active.
                let row = self.cursor - self.first;
                let first = self
                    .first
                    .saturating_add_signed(steps)
                    .min(self.matches.len().saturating_sub(ROWS));
                if first != self.first {
                    self.first = first;
                    self.cursor = first + row;
                    self.failed = false;
                }
                return;
            }
            _ => return,
        };
        self.failed = false;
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
    fn wheel_scrolls_in_both_directions_under_middle_row() {
        let names: Vec<_> = (0..12).map(|i| Entry::new(&format!("{i:02}"), 0)).collect();
        let mut search = Search::new(&names);
        search.hover(4);
        search.update(Scroll(10.0));
        assert_eq!((search.first, search.selected()), (1, Some(5)));
        search.hover(5);
        search.update(Scroll(-10.0));
        assert_eq!((search.first, search.selected()), (0, Some(4)));
        search.update(Scroll(-100.0));
        assert_eq!((search.first, search.selected()), (0, Some(4)));
        search.update(Scroll(100.0));
        assert_eq!((search.first, search.selected()), (3, Some(7)));
        search.update(Up);
        assert_eq!((search.first, search.selected()), (3, Some(6)));
    }

    #[test]
    fn hover_selects_a_visible_result_without_scrolling() {
        let names: Vec<_> = (0..12)
            .rev()
            .map(|i| Entry::new(&format!("{i:02}"), 0))
            .collect();
        let mut search = Search::new(&names);
        search.update(Scroll(20.0));
        assert_eq!(search.first, 2);
        search.hover(7);
        assert_eq!((search.selected(), search.first), (Some(7), 2));
        search.update(Down);
        assert_eq!(search.selected(), Some(6));
        search.hover(11);
        assert_eq!(search.selected(), Some(6));
    }

    #[test]
    fn selection_stays_visible_and_resets_on_query_change() {
        let names: Vec<_> = (0..10).map(|i| Entry::new(&i.to_string(), 0)).collect();
        let mut search = Search::new(&names);
        search.update(Up);
        assert_eq!(search.cursor, 0);
        for _ in 0..10 {
            search.update(Down);
        }
        assert_eq!((search.cursor, search.first), (9, 1));
        search.update(Scroll(-4.0));
        search.update(Scroll(-6.0));
        assert_eq!(search.cursor, 8);
        search.set_query("5".into(), &names);
        assert_eq!((search.selected(), search.first), (Some(5), 0));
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
