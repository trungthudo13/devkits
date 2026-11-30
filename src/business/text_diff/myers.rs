//! Linear-space Myers bisection, scheduled on a stack instead of recursive calls.
use std::collections::HashSet;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct Budget<'a> {
    remaining: usize,
    cancelled: &'a AtomicBool,
}
impl<'a> Budget<'a> {
    pub(super) fn new(cancelled: &'a AtomicBool) -> Self {
        Self {
            remaining: super::MAX_COMPARISONS,
            cancelled,
        }
    }
    pub(super) fn spend(&mut self, steps: usize) -> Result<(), String> {
        if (self.remaining & 255 == 0 || steps > 255) && self.cancelled.load(Ordering::Relaxed) {
            return Err("Comparison cancelled.".into());
        }
        self.remaining = self
            .remaining
            .checked_sub(steps)
            .ok_or("Comparison exceeds 50 million comparison steps. Try smaller sections.")?;
        Ok(())
    }
}
enum Task {
    Solve(Range<usize>, Range<usize>),
    Equal(usize, usize, usize),
}
fn have_common(a: &[usize], b: &[usize], budget: &mut Budget<'_>) -> Result<bool, String> {
    budget.spend(a.len() + b.len())?;
    let (shorter, longer) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let ids: HashSet<_> = shorter.iter().copied().collect();
    Ok(longer.iter().any(|id| ids.contains(id)))
}

// Grow edit paths from both ends, retaining only the furthest x per diagonal.
fn bisect(a: &[usize], b: &[usize], budget: &mut Budget<'_>) -> Result<(usize, usize), String> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let depth_limit = (n + m + 1) / 2;
    let offset = depth_limit + 1;
    let size = (2 * depth_limit + 3) as usize;
    let mut forward = vec![-1_isize; size];
    let mut backward = vec![-1_isize; size];
    forward[(offset + 1) as usize] = 0;
    backward[(offset + 1) as usize] = 0;
    let delta = n - m;
    let odd = delta % 2 != 0;
    let (mut front_start, mut front_end, mut back_start, mut back_end) = (0, 0, 0, 0);
    for depth in 0..=depth_limit {
        for k in (-depth + front_start..=depth - front_end).step_by(2) {
            budget.spend(1)?;
            let index = (offset + k) as usize;
            let mut x = if k == -depth || (k != depth && forward[index - 1] < forward[index + 1]) {
                forward[index + 1]
            } else {
                forward[index - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                budget.spend(1)?;
                x += 1;
                y += 1;
            }
            forward[index] = x;
            if x > n {
                front_end += 2;
            } else if y > m {
                front_start += 2;
            } else if odd {
                let other = offset + delta - k;
                if (0..size as isize).contains(&other)
                    && backward[other as usize] >= 0
                    && x >= n - backward[other as usize]
                {
                    return Ok((x as usize, y as usize));
                }
            }
        }
        for k in (-depth + back_start..=depth - back_end).step_by(2) {
            budget.spend(1)?;
            let index = (offset + k) as usize;
            let mut x = if k == -depth || (k != depth && backward[index - 1] < backward[index + 1])
            {
                backward[index + 1]
            } else {
                backward[index - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[(n - x - 1) as usize] == b[(m - y - 1) as usize] {
                budget.spend(1)?;
                x += 1;
                y += 1;
            }
            backward[index] = x;
            if x > n {
                back_end += 2;
            } else if y > m {
                back_start += 2;
            } else if !odd {
                let other = offset + delta - k;
                if (0..size as isize).contains(&other) && forward[other as usize] >= n - x {
                    let front_x = forward[other as usize];
                    return Ok((front_x as usize, (front_x - delta + k) as usize));
                }
            }
        }
    }
    Err("Could not align these texts. Try smaller sections.".into())
}

pub(super) fn matches(
    a: &[usize],
    b: &[usize],
    budget: &mut Budget<'_>,
) -> Result<Vec<(usize, usize)>, String> {
    let mut tasks = vec![Task::Solve(0..a.len(), 0..b.len())];
    let mut matches = Vec::new();
    while let Some(task) = tasks.pop() {
        budget.spend(1)?;
        let (mut left, mut right) = match task {
            Task::Equal(a, b, len) => {
                matches.extend((0..len).map(|offset| (a + offset, b + offset)));
                continue;
            }
            Task::Solve(a, b) => (a, b),
        };
        while !left.is_empty() && !right.is_empty() && a[left.start] == b[right.start] {
            budget.spend(1)?;
            matches.push((left.start, right.start));
            left.start += 1;
            right.start += 1;
        }
        let mut suffix = 0;
        while !left.is_empty() && !right.is_empty() && a[left.end - 1] == b[right.end - 1] {
            budget.spend(1)?;
            left.end -= 1;
            right.end -= 1;
            suffix += 1;
        }
        if suffix > 0 {
            tasks.push(Task::Equal(left.end, right.end, suffix));
        }
        if left.is_empty() || right.is_empty() {
            continue;
        }
        if left.len() == 1 {
            for index in right {
                budget.spend(1)?;
                if a[left.start] == b[index] {
                    matches.push((left.start, index));
                    break;
                }
            }
            continue;
        }
        if right.len() == 1 {
            for index in left {
                budget.spend(1)?;
                if a[index] == b[right.start] {
                    matches.push((index, right.start));
                    break;
                }
            }
            continue;
        }
        if !have_common(&a[left.clone()], &b[right.clone()], budget)? {
            continue;
        }
        let (x, y) = bisect(&a[left.clone()], &b[right.clone()], budget)?;
        if (x == 0 && y == 0) || (x == left.len() && y == right.len()) {
            return Err("Could not align these texts. Try smaller sections.".into());
        }
        let (x, y) = (left.start + x, right.start + y);
        tasks.push(Task::Solve(x..left.end, y..right.end));
        tasks.push(Task::Solve(left.start..x, right.start..y));
    }
    Ok(matches)
}
