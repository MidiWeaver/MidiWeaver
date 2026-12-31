//! How busy the processor is, and because of what.

use std::fs;

use serde_json::{Value, json};

/// The time that everything has spent since the start of the Pi, in the units of
/// the kernel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Times {
    all: u64,
    idle: u64,
    cores: u64,
    /// The process of the engine, if there is one.
    engine: Option<(u32, u64)>,
    own: u64,
}

#[derive(Default)]
pub struct Load {
    last: Option<Times>,
}

impl Load {
    /// The share of each one since the last call, in percent of all the cores.
    /// `None` the first time, or if the kernel does not tell.
    pub fn measure(&mut self, engine: Option<u32>) -> Option<Value> {
        let (all, idle, cores) = whole(&fs::read_to_string("/proc/stat").ok()?)?;
        let process = |name: &str| {
            let text = fs::read_to_string(format!("/proc/{name}/stat")).ok()?;
            spent(&text)
        };
        let now = Times {
            all,
            idle,
            cores,
            engine: engine.and_then(|id| Some((id, process(&id.to_string())?))),
            own: process("self")?,
        };
        let last = self.last.replace(now)?;
        shares(&last, &now)
    }
}

fn shares(last: &Times, now: &Times) -> Option<Value> {
    let all = now.all.checked_sub(last.all).filter(|all| *all > 0)?;
    #[expect(clippy::cast_precision_loss)]
    let share = |time: u64| (time.min(all) as f64 / all as f64 * 1000.0).round() / 10.0;
    let busy = all.saturating_sub(now.idle.saturating_sub(last.idle));
    let engine = match (last.engine, now.engine) {
        (Some((old, before)), Some((new, after))) if old == new => {
            Some(after.saturating_sub(before))
        }
        _ => None,
    };
    let own = now.own.saturating_sub(last.own);
    let rest = busy.saturating_sub(own + engine.unwrap_or(0));
    Some(json!({
        "engine": engine.map(share),
        "web": share(own),
        "system": share(rest),
        "cores": now.cores,
    }))
}

/// From `/proc/stat`: the time of all the cores, the part when they did nothing,
/// and how many there are.
fn whole(text: &str) -> Option<(u64, u64, u64)> {
    let first = text.lines().next()?.strip_prefix("cpu ")?;
    // The last two are already in the first two.
    let times = first.split_whitespace().take(8).map(str::parse);
    let times: Vec<u64> = times.collect::<Result<_, _>>().ok()?;
    let idle = times.get(3)? + times.get(4)?;
    let cores = text.lines().skip(1).filter(|line| line.starts_with("cpu"));
    Some((times.iter().sum(), idle, cores.count() as u64))
}

/// From `/proc/<process>/stat`: the time that it has spent. Its name, between
/// brackets, may hold anything.
fn spent(text: &str) -> Option<u64> {
    let (_, rest) = text.rsplit_once(')')?;
    let mut fields = rest.split_whitespace().skip(11);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    Some(user + system)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_times_of_the_kernel_are_read() {
        let text = "cpu  10 1 5 80 4 0 0 0 9 9\ncpu0 5 0 0 0 0\ncpu1 5 0 0 0 0\nintr 1\n";
        assert_eq!(whole(text), Some((100, 84, 2)));
        assert_eq!(whole("intr 1"), None);
        let text = "12 (a) b (c)) S 1 1 1 0 -1 4194560 1 0 0 0 7 3 0 0 20 0";
        assert_eq!(spent(text), Some(10));
        assert_eq!(spent("12"), None);
        // The real ones too.
        let mut load = Load::default();
        assert_eq!(load.measure(None), None);
        assert!(load.last.is_some_and(|times| times.cores > 0));
    }

    #[test]
    fn each_one_has_its_share() {
        let last = Times {
            all: 1000,
            idle: 500,
            cores: 4,
            engine: Some((1, 50)),
            own: 10,
        };
        let now = Times {
            all: 1400,
            idle: 840,
            engine: Some((1, 58)),
            own: 12,
            ..last
        };
        assert_eq!(
            shares(&last, &now),
            Some(json!({ "engine": 2.0, "web": 0.5, "system": 12.5, "cores": 4 }))
        );
        // Another engine has begun.
        let other = Times {
            engine: Some((2, 3)),
            ..now
        };
        assert_eq!(shares(&last, &other).unwrap()["engine"], Value::Null);
        assert_eq!(shares(&last, &last), None);
    }
}
