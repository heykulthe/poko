//! How much of the AI she used: tokens in/out, requests and an estimated
//! cost, for today and this month. Kept in `usage.txt` next to her config,
//! so the monthly cap holds across restarts.

use std::fs;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    pub input: u64,
    pub output: u64,
    pub reqs: u32,
    /// US dollars (reported by the CLI, else estimated from list prices; 0 = unknown)
    pub cost: f64,
}

impl Tally {
    fn add(&mut self, i: u64, o: u64, cost: f64) {
        self.input += i;
        self.output += o;
        self.reqs += 1;
        self.cost += cost;
    }
    pub fn tokens(&self) -> u64 {
        self.input + self.output
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ledger {
    /// local day number / month key (year*12 + month) the tallies belong to
    pub day: i64,
    pub month: i64,
    pub today: Tally,
    pub this_month: Tally,
    pub all_time: Tally,
    /// last reply: (input, output, cost, model)
    pub last: (u64, u64, f64, String),
}

/// List price in $ per million tokens (input, output) for a model id or label.
pub fn price(model: &str) -> Option<(f64, f64)> {
    let m = model.to_lowercase();
    let table: &[(&str, (f64, f64))] = &[
        ("fable-5-2", (8.0, 40.0)),
        ("mythos-5-2", (8.0, 40.0)),
        ("fable-5", (10.0, 50.0)),
        ("mythos-5", (10.0, 50.0)),
        ("opus-5-5", (4.0, 20.0)),
        ("opus-5", (5.0, 25.0)),
        ("opus-4", (5.0, 25.0)),
        ("sonnet-5", (2.0, 10.0)),
        ("sonnet-4", (3.0, 15.0)),
        ("haiku-5-5", (0.10, 0.50)),
        ("haiku-4", (1.0, 5.0)),
    ];
    table.iter().find(|(k, _)| m.contains(k)).map(|(_, p)| *p)
}

pub fn estimate(model: &str, input: u64, output: u64) -> f64 {
    price(model).map(|(i, o)| (input as f64 * i + output as f64 * o) / 1e6).unwrap_or(0.0)
}

fn path() -> std::path::PathBuf {
    crate::store::config_dir().join("usage.txt")
}

impl Ledger {
    pub fn load() -> Ledger {
        if cfg!(test) {
            return Ledger::default();
        }
        let text = fs::read_to_string(path()).unwrap_or_default();
        let mut l = Ledger::default();
        for line in text.lines() {
            let mut it = line.split_whitespace();
            let (Some(k), rest) = (it.next(), it.collect::<Vec<_>>()) else { continue };
            let num = |i: usize| rest.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            let tally = || Tally { input: num(0) as u64, output: num(1) as u64, reqs: num(2) as u32, cost: num(3) };
            match k {
                "day" => l.day = num(0) as i64,
                "month" => l.month = num(0) as i64,
                "today" => l.today = tally(),
                "this_month" => l.this_month = tally(),
                "all_time" => l.all_time = tally(),
                _ => {}
            }
        }
        l
    }

    fn save(&self) {
        if cfg!(test) {
            return;
        }
        let t = |n: &str, t: &Tally| format!("{n} {} {} {} {:.6}\n", t.input, t.output, t.reqs, t.cost);
        let s = format!(
            "# Poko's AI usage (tokens in, out, requests, est. $)\nday {}\nmonth {}\n{}{}{}",
            self.day,
            self.month,
            t("today", &self.today),
            t("this_month", &self.this_month),
            t("all_time", &self.all_time)
        );
        let _ = fs::create_dir_all(crate::store::config_dir());
        let _ = fs::write(path(), s);
    }

    /// Start new tallies when the day / month changed.
    pub fn roll(&mut self, day: i64, month: i64) {
        if self.day != day {
            self.day = day;
            self.today = Tally::default();
        }
        if self.month != month {
            self.month = month;
            self.this_month = Tally::default();
        }
    }

    /// One finished request. `cost` = what the provider reported, if it did.
    pub fn record(&mut self, day: i64, month: i64, input: u64, output: u64, cost: Option<f64>, model: &str) {
        self.roll(day, month);
        let c = cost.unwrap_or_else(|| estimate(model, input, output));
        self.today.add(input, output, c);
        self.this_month.add(input, output, c);
        self.all_time.add(input, output, c);
        self.last = (input, output, c, model.to_string());
        self.save();
    }

    /// The monthly token cap is used up (0 = no cap).
    pub fn over_cap(&self, cap: u64, month: i64) -> bool {
        cap > 0 && self.month == month && self.this_month.tokens() >= cap
    }
}

/// "12.3k" / "1.2M"
pub fn short(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1000..=999_999 => format!("{:.1}k", n as f64 / 1e3).replace(".0k", "k"),
        _ => format!("{:.1}M", n as f64 / 1e6).replace(".0M", "M"),
    }
}

/// "$0.42" / "<$0.01" / "—"
pub fn dollars(c: f64) -> String {
    if c <= 0.0 {
        "—".into()
    } else if c < 0.01 {
        "<$0.01".into()
    } else {
        format!("${c:.2}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_and_rollover() {
        assert_eq!(price("anthropic.claude-opus-5-5"), Some((4.0, 20.0)));
        assert_eq!(price("claude-opus-5"), Some((5.0, 25.0)), "opus-5 isn't mistaken for 5.5");
        assert_eq!(price("Claude (claude-haiku-5-5)"), Some((0.10, 0.50)));
        assert_eq!(price("gpt-5"), None);
        assert!((estimate("claude-sonnet-5-5", 1_000_000, 100_000) - 3.0).abs() < 1e-9);
        let mut l = Ledger::default();
        l.roll(100, 5);
        l.today.add(10, 5, 0.0);
        l.this_month.add(10, 5, 0.0);
        l.roll(101, 5);
        assert_eq!(l.today, Tally::default(), "new day");
        assert_eq!(l.this_month.tokens(), 15, "same month");
        assert!(l.over_cap(15, 5) && !l.over_cap(0, 5) && !l.over_cap(15, 6));
        assert_eq!(short(12_345), "12.3k");
        assert_eq!(dollars(0.004), "<$0.01");
    }
}
