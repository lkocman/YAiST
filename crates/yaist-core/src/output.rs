//! What actions return: structured enough for panels to render and for the LLM
//! to read.

#[derive(Clone, Debug)]
pub struct Column {
    /// Matches a parameter name when a row is used to fill in a row action.
    /// A key starting with `_` (`_boot` for the parameter `boot`) is for
    /// row actions only: clients don't show the column.
    pub key: &'static str,
    pub title: &'static str,
}

/// The hidden column in which a row names the actions it offers (action
/// ids, space-separated), for next steps that take nothing from the row
/// (Troubleshoot's freeze row offers Enable crash dumps). An action named
/// there on any row fits only the rows that name it.
pub const OFFERS: &str = "_offers";

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<String>>,
    /// Columns kept when there isn't room for all of them (the rest show on
    /// request and in a row's details); empty means all.
    pub essential: Vec<&'static str>,
}

impl Table {
    pub fn new(columns: &[(&'static str, &'static str)]) -> Self {
        Self { columns: columns.iter().map(|&(key, title)| Column { key, title }).collect(), rows: Vec::new(), essential: Vec::new() }
    }

    pub fn essential(mut self, keys: &[&'static str]) -> Self {
        self.essential = keys.to_vec();
        self
    }

    pub fn is_essential(&self, column: usize) -> bool {
        self.essential.is_empty() || self.columns.get(column).is_some_and(|c| self.essential.contains(&c.key))
    }

    pub fn push(&mut self, row: Vec<String>) {
        self.rows.push(row);
    }

    /// The value for `key` in `row`, from the column `key` or the hidden
    /// column `_key`.
    pub fn cell<'a>(&'a self, row: &'a [String], key: &str) -> Option<&'a str> {
        let i = self.position(key)?;
        row.get(i).map(String::as_str)
    }

    /// Whether the table has a column, shown or hidden, for `key`.
    pub fn has(&self, key: &str) -> bool {
        self.position(key).is_some()
    }

    fn position(&self, key: &str) -> Option<usize> {
        self.columns.iter().position(|c| c.key == key).or_else(|| self.columns.iter().position(|c| c.key.strip_prefix('_') == Some(key)))
    }

    /// Whether a column is for row actions only (its key starts with `_`).
    pub fn is_hidden(&self, column: usize) -> bool {
        self.columns.get(column).is_some_and(|c| c.key.starts_with('_'))
    }

    /// A copy without the hidden columns, for showing.
    pub fn visible(&self) -> Table {
        let keep: Vec<usize> = (0..self.columns.len()).filter(|&c| !self.is_hidden(c)).collect();
        Table {
            columns: keep.iter().map(|&c| self.columns[c].clone()).collect(),
            rows: self.rows.iter().map(|r| keep.iter().map(|&c| r.get(c).cloned().unwrap_or_default()).collect()).collect(),
            essential: self.essential.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Output {
    /// A finished change, described in one line.
    Done(String),
    Text(String),
    Facts(Vec<(String, String)>),
    Table(Table),
}

impl Output {
    /// Plain-text rendering for the LLM, cut to `max_rows` table rows.
    pub fn to_llm_text(&self, max_rows: usize) -> String {
        match self {
            Output::Done(s) | Output::Text(s) => s.clone(),
            Output::Facts(facts) => facts.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n"),
            Output::Table(t) => {
                let mut out = t.columns.iter().map(|c| c.key).collect::<Vec<_>>().join(" | ");
                for row in t.rows.iter().take(max_rows) {
                    out.push('\n');
                    out.push_str(&row.join(" | "));
                }
                if t.rows.len() > max_rows {
                    out.push_str(&format!("\n… {} more rows", t.rows.len() - max_rows));
                }
                if t.rows.is_empty() {
                    out.push_str("\n(no rows)");
                }
                out
            }
        }
    }

    /// One-line summary for conversation entries.
    pub fn headline(&self) -> String {
        match self {
            Output::Done(s) => s.clone(),
            Output::Text(s) => s.lines().next().unwrap_or("").to_owned(),
            Output::Facts(f) => format!("{} facts", f.len()),
            Output::Table(t) => format!("{} rows", t.rows.len()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_columns_feed_row_actions_only() {
        let mut t = Table::new(&[("problem", "Problem"), ("_boot", ""), ("_offers", "")]);
        t.push(vec!["Freeze".into(), "-1".into(), "boot.enable_kdump".into()]);
        assert_eq!(t.cell(&t.rows[0], "boot"), Some("-1"));
        assert_eq!(t.cell(&t.rows[0], "_offers"), Some("boot.enable_kdump"));
        assert!(t.has("boot") && !t.has("kind"));
        assert!(!t.is_hidden(0) && t.is_hidden(1));
        let v = t.visible();
        assert_eq!((v.columns.len(), v.rows[0].clone()), (1, vec!["Freeze".to_owned()]));
    }
}
