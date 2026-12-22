use lynx_host::WindowInput;
use pinyin::ToPinyin;
use std::cmp::Reverse;
use unicode_segmentation::UnicodeSegmentation;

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
    caret: usize,
    killed: String,
    pub preedit: String,
    pub matches: Vec<usize>,
    pub cursor: usize,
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
        if !self.preedit.is_empty() {
            return false;
        }
        if self.query.is_empty() {
            return true;
        }
        self.query.clear();
        self.caret = 0;
        self.failed = false;
        self.filter(names);
        false
    }

    pub fn visible_input(&self, limit: usize) -> (&str, &str, &str) {
        let (left, right) = self.query.split_at(self.caret);
        let tail = |s: &str, n: usize| {
            s.grapheme_indices(true)
                .rev()
                .nth(n)
                .map_or(0, |(i, g)| i + g.len())
        };
        let composed = &self.preedit[tail(&self.preedit, limit)..];
        let room = limit - composed.graphemes(true).count();
        let left_len = left.graphemes(true).take(room).count();
        let right_len = right.graphemes(true).take(room).count();
        let after = right_len.min((room / 2).max(room - left_len));
        let end = right
            .grapheme_indices(true)
            .nth(after)
            .map_or(right.len(), |(i, _)| i);
        (&left[tail(left, room - after)..], composed, &right[..end])
    }

    pub fn update(&mut self, event: WindowInput, names: &[Entry]) {
        if let WindowInput::Preedit(text) = event {
            self.preedit = text;
            return;
        }
        if !self.preedit.is_empty() && !matches!(event, WindowInput::Text(_)) {
            return;
        }
        self.failed = false;
        let delta = match event {
            WindowInput::Down | WindowInput::Ctrl('n') => 1,
            WindowInput::Up | WindowInput::Ctrl('p') => -1,
            WindowInput::Scroll(y) => {
                self.scroll += y;
                let steps = (self.scroll / 10.0).trunc() as isize;
                self.scroll %= 10.0;
                steps
            }
            _ => {
                if self.edit(event) {
                    // An edit can join graphemes across either side of the caret.
                    self.caret = self
                        .query
                        .grapheme_indices(true)
                        .find(|(i, _)| *i >= self.caret)
                        .map_or(self.query.len(), |(i, _)| i);
                    self.filter(names);
                }
                return;
            }
        };
        self.cursor = self
            .cursor
            .saturating_add_signed(delta)
            .min(self.matches.len().saturating_sub(1));
        self.first = self
            .first
            .clamp(self.cursor.saturating_sub(ROWS - 1), self.cursor);
    }

    fn edit(&mut self, event: WindowInput) -> bool {
        use WindowInput::*;
        let (left, right) = self.query.split_at(self.caret);
        let prev = || {
            left.grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i)
        };
        let next = || self.caret + right.graphemes(true).next().map_or(0, str::len);
        let range = match event {
            Ctrl(key @ ('a' | 'e' | 'b' | 'f')) => {
                self.caret = match key {
                    'a' => 0,
                    'e' => self.query.len(),
                    'b' => prev(),
                    _ => next(),
                };
                return false;
            }
            Text(text) => {
                self.preedit.clear();
                self.query.insert_str(self.caret, &text);
                self.caret += text.len();
                return !text.is_empty();
            }
            Ctrl('y') => {
                self.query.insert_str(self.caret, &self.killed);
                self.caret += self.killed.len();
                return !self.killed.is_empty();
            }
            Ctrl('u') => 0..self.caret,
            Ctrl('k') => self.caret..self.query.len(),
            Ctrl('w') => {
                let start = left
                    .unicode_word_indices()
                    .next_back()
                    .map_or(0, |(i, _)| i);
                start..self.caret
            }
            Backspace | Ctrl('h') => prev()..self.caret,
            Ctrl('d') => self.caret..next(),
            _ => return false,
        };
        if range.is_empty() {
            return false;
        }
        if matches!(event, Ctrl('u' | 'k' | 'w')) {
            self.killed = self.query[range.clone()].to_owned();
        }
        self.caret = range.start;
        self.query.replace_range(range, "");
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use WindowInput::*;

    #[test]
    fn edits_that_join_graphemes_keep_the_caret_on_a_boundary() {
        for event in [Text("\u{200d}".into()), Ctrl('y'), Backspace] {
            let mut s = Search::new(&[]);
            s.update(Text("\u{200d}".into()), &[]);
            s.update(Ctrl('u'), &[]);
            let input = if matches!(event, Backspace) {
                "🇨x🇳"
            } else {
                "👩💻"
            };
            s.update(Text(input.into()), &[]);
            s.update(Ctrl('b'), &[]);
            s.update(event, &[]);
            assert_eq!(s.query.graphemes(true).count(), 1);
            assert_eq!(s.caret, s.query.len());
            s.update(Backspace, &[]);
            assert_eq!(s.query, "");
        }
    }

    #[test]
    fn word_cut_includes_trailing_punctuation_and_spaces() {
        for (input, remaining) in [("foo bar.", "foo "), ("foo bar...  ", "foo "), ("?!", "")] {
            let mut s = Search::new(&[]);
            s.update(Text(input.into()), &[]);
            s.update(Ctrl('w'), &[]);
            assert_eq!(s.query, remaining);
            s.update(Ctrl('y'), &[]);
            assert_eq!(s.query, input);
        }
    }

    #[test]
    fn edit_in_the_middle_without_splitting_graphemes() {
        let mut s = Search::new(&[]);
        s.update(Text("终e\u{301}端".into()), &[]);
        s.update(Ctrl('b'), &[]);
        s.update(Ctrl('h'), &[]);
        assert_eq!(s.visible_input(18), ("终", "", "端"));
        s.update(Preedit("wen".into()), &[]);
        s.update(Ctrl('a'), &[]);
        assert_eq!(s.visible_input(18), ("终", "wen", "端"));
        s.update(Text("文".into()), &[]);
        s.update(Ctrl('a'), &[]);
        s.update(Ctrl('f'), &[]);
        s.update(Ctrl('d'), &[]);
        assert_eq!(s.query, "终端");
        s.update(Ctrl('e'), &[]);
        s.update(Backspace, &[]);
        assert_eq!(s.query, "终");
    }

    #[test]
    fn cuts_and_yanks_follow_the_caret() {
        let mut s = Search::new(&[]);
        s.update(Text("one two  三".into()), &[]);
        s.update(Ctrl('b'), &[]);
        s.update(Ctrl('w'), &[]);
        assert_eq!(s.visible_input(18), ("one ", "", "三"));
        s.update(Ctrl('y'), &[]);
        assert_eq!(s.query, "one two  三");
        s.update(Ctrl('u'), &[]);
        assert_eq!(s.query, "三");
        s.update(Ctrl('y'), &[]);
        s.update(Ctrl('k'), &[]);
        assert_eq!(s.query, "one two  ");
        s.update(Ctrl('a'), &[]);
        s.update(Ctrl('y'), &[]);
        assert_eq!(s.query, "三one two  ");
    }

    #[test]
    fn escape_respects_composition_then_clears_then_closes() {
        let names = [Entry::new("终端", 1), Entry::new("Code", 0)];
        let mut s = Search::new(&names);
        s.update(Text("code".into()), &names);
        s.update(Preedit("zh".into()), &names);
        assert!(!s.escape(&names));
        assert_eq!(s.query, "code");
        s.update(Preedit(String::new()), &names);
        assert!(!s.escape(&names));
        assert_eq!(s.visible_input(18), ("", "", ""));
        assert_eq!(s.selected(), Some(0));
        assert!(s.escape(&names));
    }

    #[test]
    fn long_input_keeps_the_caret_and_composition_visible() {
        let mut s = Search::new(&[]);
        s.update(Text("一二三四五六".into()), &[]);
        assert_eq!(s.visible_input(4), ("三四五六", "", ""));
        s.update(Ctrl('a'), &[]);
        assert_eq!(s.visible_input(4), ("", "", "一二三四"));
        s.update(Ctrl('f'), &[]);
        s.update(Preedit("zh".into()), &[]);
        assert_eq!(s.visible_input(4), ("一", "zh", "二"));
    }

    #[test]
    fn prefix_precedes_substring_and_backspace_removes_unicode() {
        let names = ["a code", "code editor", "终端"].map(|name| Entry::new(name, 0));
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
        let names = ["abc", "终端"].map(|name| Entry::new(name, 0));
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
        let names: Vec<_> = (0..10).map(|i| Entry::new(&i.to_string(), 0)).collect();
        let mut search = Search::new(&names);
        search.update(Up, &names);
        assert_eq!(search.cursor, 0);
        for _ in 0..10 {
            search.update(Down, &names);
        }
        assert_eq!((search.cursor, search.first), (9, 1));
        search.update(Scroll(-4.0), &names);
        search.update(Scroll(-6.0), &names);
        assert_eq!(search.cursor, 8);
        search.update(Text("5".into()), &names);
        assert_eq!((search.selected(), search.first), (Some(5), 0));
    }

    #[test]
    fn matching_uses_chinese_pinyin_initials_and_ordered_characters() {
        let names = ["终端模拟器", "Visual Studio Code"].map(|name| Entry::new(name, 0));
        for (query, expected) in [("终模", 0), ("zhongduan", 0), ("ZDMNQ", 0), ("vsc", 1)] {
            let mut search = Search::new(&names);
            search.update(Text(query.into()), &names);
            assert_eq!(search.matches, [expected], "{query}");
        }
        let mut search = Search::new(&names);
        search.update(Text("模终".into()), &names);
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
        search.update(Text("code".into()), &names);
        assert_eq!(search.matches, [0, 2, 1, 3]);
    }
}
