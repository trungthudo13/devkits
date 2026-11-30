//! Exact line and character comparison using bounded, cancellable Myers diff.
use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
mod myers;

pub const MAX_TEXT: usize = 2 * 1024 * 1024;
pub const MAX_COMPARISONS: usize = 50_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    /// One-based line number in this side's source.
    pub number: usize,
    /// Line content without its LF or CRLF terminator. A lone CR is retained.
    pub text: String,
    pub has_newline: bool,
    /// Changed UTF-8 byte ranges within text, on character boundaries.
    pub changes: Vec<Range<usize>>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffRow {
    /// The new/compared text, displayed on the left.
    pub compare: Option<DiffLine>,
    /// The original text, displayed on the right.
    pub original: Option<DiffLine>,
    /// Changed rows color compare lines green and original lines red.
    pub changed: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffResult {
    pub rows: Vec<DiffRow>,
    pub added: usize,
    pub deleted: usize,
    pub unchanged: usize,
}
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct Line<'a> {
    text: &'a str,
    has_newline: bool,
}
fn lines(text: &str) -> Vec<Line<'_>> {
    text.split_inclusive('\n')
        .map(|line| {
            let has_newline = line.ends_with('\n');
            let text = if has_newline {
                let content = &line[..line.len() - 1];
                content.strip_suffix('\r').unwrap_or(content)
            } else {
                line
            };
            Line { text, has_newline }
        })
        .collect()
}
fn line_ids<'a>(lines: &[Line<'a>], interned: &mut HashMap<Line<'a>, usize>) -> Vec<usize> {
    lines
        .iter()
        .map(|line| {
            let next = interned.len();
            *interned.entry(*line).or_insert(next)
        })
        .collect()
}
type ChangedRanges = (Vec<Range<usize>>, Vec<Range<usize>>);
fn character_changes(
    a: &str,
    b: &str,
    budget: &mut myers::Budget<'_>,
) -> Result<ChangedRanges, String> {
    let tokens = |s: &str| s.chars().map(|ch| ch as usize).collect::<Vec<_>>();
    let (left, right) = (tokens(a), tokens(b));
    let matches = myers::matches(&left, &right, budget)?;
    let boundaries = |s: &str| {
        s.char_indices()
            .map(|(index, _)| index)
            .chain([s.len()])
            .collect::<Vec<_>>()
    };
    let (left_bytes, right_bytes) = (boundaries(a), boundaries(b));
    let (mut left_changes, mut right_changes) = (Vec::new(), Vec::new());
    let (mut i, mut j) = (0, 0);
    for (next_i, next_j) in matches.into_iter().chain([(left.len(), right.len())]) {
        if next_i > i {
            left_changes.push(left_bytes[i]..left_bytes[next_i]);
        }
        if next_j > j {
            right_changes.push(right_bytes[j]..right_bytes[next_j]);
        }
        i = next_i + 1;
        j = next_j + 1;
    }
    Ok((left_changes, right_changes))
}

/// Compare the left/new text against the right/original text.
///
/// Myers finds a shortest line edit script using linear working memory and an
/// explicit stack. Changed line pairs receive a second Myers pass over Unicode
/// characters. LF and CRLF are equivalent; a final newline is significant.
pub fn compare(compare: &str, original: &str) -> Result<DiffResult, String> {
    compare_cancellable(compare, original, &AtomicBool::new(false))
}

/// Stop obsolete background comparisons when either source is edited again.
pub fn compare_cancellable(
    compare: &str,
    original: &str,
    cancelled: &AtomicBool,
) -> Result<DiffResult, String> {
    if compare.len() > MAX_TEXT || original.len() > MAX_TEXT {
        return Err("Each text must be at most 2 MiB.".into());
    }
    if cancelled.load(Ordering::Relaxed) {
        return Err("Comparison cancelled.".into());
    }
    let compare = lines(compare);
    let original = lines(original);
    let mut interned = HashMap::new();
    let compare_ids = line_ids(&compare, &mut interned);
    let original_ids = line_ids(&original, &mut interned);
    let mut budget = myers::Budget::new(cancelled);
    let matches = myers::matches(&compare_ids, &original_ids, &mut budget)?;
    let source_line = |source: &[Line<'_>], index: usize| DiffLine {
        number: index + 1,
        text: source[index].text.to_owned(),
        has_newline: source[index].has_newline,
        changes: Vec::new(),
    };
    let mut result = DiffResult::default();
    let (mut a, mut b) = (0, 0);
    for (next_a, next_b) in matches.into_iter().chain([(compare.len(), original.len())]) {
        result.added += next_a - a;
        result.deleted += next_b - b;
        for offset in 0..(next_a - a).max(next_b - b) {
            budget.spend(1)?;
            let mut left = (a + offset < next_a).then(|| source_line(&compare, a + offset));
            let mut right = (b + offset < next_b).then(|| source_line(&original, b + offset));
            match (&mut left, &mut right) {
                (Some(left), Some(right)) => {
                    (left.changes, right.changes) =
                        character_changes(&left.text, &right.text, &mut budget)?;
                }
                (Some(line), None) | (None, Some(line)) if !line.text.is_empty() => {
                    line.changes.push(0..line.text.len());
                }
                _ => {}
            }
            result.rows.push(DiffRow {
                compare: left,
                original: right,
                changed: true,
            });
        }
        if next_a < compare.len() {
            result.rows.push(DiffRow {
                compare: Some(source_line(&compare, next_a)),
                original: Some(source_line(&original, next_b)),
                changed: false,
            });
            result.unchanged += 1;
        }
        a = next_a + 1;
        b = next_b + 1;
    }
    Ok(result)
}
