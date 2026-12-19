use crate::{platform::now, sensors::*};
use std::{
    collections::{HashMap, VecDeque},
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
    time::Instant,
};
#[derive(Default)]
pub struct Stats {
    pub n: u64,
    pub min: f64,
    pub max: f64,
    pub avg: f64,
    pub history: VecDeque<(Instant, Option<f64>)>,
    pub limit: Option<(bool, f64)>,
    pub alarming: bool,
}
impl Stats {
    pub fn add(&mut self, t: Instant, v: Option<f64>) -> bool {
        if self.history.len() >= 1801 {
            self.history.pop_front();
        }
        self.history.push_back((t, v));
        let Some(x) = v else {
            self.alarming = false;
            return false;
        };
        self.n += 1;
        if self.n == 1 {
            self.min = x;
            self.max = x;
        }
        self.min = self.min.min(x);
        self.max = self.max.max(x);
        self.avg += (x - self.avg) / self.n as f64;
        let was = self.alarming;
        self.alarming = self.limit.is_some_and(|(above, threshold)| {
            if above {
                x >= threshold
            } else {
                x <= threshold
            }
        });
        self.alarming && !was
    }
    pub fn recent(&self) -> Option<(f64, u64)> {
        let end = self.history.back()?.0;
        let mut last = end;
        let (mut sum, mut count) = (0., 0);
        for &(t, v) in self.history.iter().rev() {
            if end.duration_since(t).as_secs() > 30 || last.duration_since(t).as_secs() > 13 {
                break;
            }
            let Some(v) = v else { break };
            sum += v;
            count += 1;
            last = t;
        }
        (count > 0).then(|| (sum / count as f64, end.duration_since(last).as_secs()))
    }
}
#[derive(Default)]
pub struct Session {
    pub sample: Sample,
    pub catalog: Vec<Row>,
    pub stats: HashMap<String, Stats>,
    pub samples: u64,
    pub log: Option<BufWriter<File>>,
    pub stamp: String,
    pub alarm: String,
}
fn create(path: &Path, head: &str) -> io::Result<BufWriter<File>> {
    let mut f = BufWriter::new(File::create(path)?);
    writeln!(f, "\u{feff}{head}")?;
    f.flush()?;
    Ok(f)
}
fn csv(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}
impl Session {
    pub fn push(&mut self, s: Sample) -> io::Result<()> {
        let t = Instant::now();
        self.samples += 1;
        self.stamp = now();
        self.alarm.clear();
        for r in &s.rows {
            if !self.stats.contains_key(&r.key) {
                self.catalog.push(r.clone());
                self.stats.insert(r.key.clone(), Stats::default());
            }
        }
        self.catalog.sort_by_key(|r| r.group);
        for r in &self.catalog {
            let st = self.stats.get_mut(&r.key).unwrap();
            if st.add(t, s.get(&r.key)) {
                self.alarm = format!("{} 达到提醒值", r.name)
            }
        }
        self.sample = s;
        if let Some(f) = &mut self.log {
            for r in &self.sample.rows {
                writeln!(
                    f,
                    "{},{},{},{},{:.5},{}",
                    self.stamp,
                    match self.sample.ac {
                        Some(true) => "接电",
                        Some(false) => "电池",
                        None => "未知",
                    },
                    GROUPS[r.group],
                    csv(&r.name),
                    r.value,
                    r.unit
                )?;
            }
            f.flush()?;
        }
        Ok(())
    }
    pub fn log(&mut self, path: &Path) -> io::Result<()> {
        self.log = Some(create(path, "时间,供电,类别,传感器,读数,单位")?);
        Ok(())
    }
    pub fn export(&self, path: &Path) -> io::Result<()> {
        let mut f = create(path, "时间,类别,传感器,当前,最低,最高,平均,单位,样本数")?;
        for r in &self.catalog {
            let st = &self.stats[&r.key];
            let cur = self
                .sample
                .get(&r.key)
                .map(|x| format!("{x:.5}"))
                .unwrap_or_default();
            writeln!(
                f,
                "{},{},{},{},{:.5},{:.5},{:.5},{},{}",
                self.stamp,
                GROUPS[r.group],
                csv(&r.name),
                cur,
                st.min,
                st.max,
                st.avg,
                r.unit,
                st.n
            )?;
        }
        f.flush()
    }
    pub fn reset_model(&mut self) {
        for k in ["low", "high"] {
            self.stats.remove(k);
        }
        self.catalog.retain(|r| r.group != 2);
        self.sample.rows.retain(|r| r.group != 2);
    }
    pub fn reset(&mut self) {
        self.samples = 0;
        self.alarm.clear();
        for st in self.stats.values_mut() {
            *st = Stats {
                limit: st.limit,
                ..Stats::default()
            };
        }
        self.sample.rows.clear();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stats() {
        let mut a = Stats::default();
        let t = Instant::now();
        a.add(t, Some(-3.));
        a.add(t, None);
        a.add(t, Some(5.));
        assert_eq!((a.min, a.max, a.avg, a.n), (-3., 5., 1., 2));
        assert_eq!(a.recent().unwrap().0, 5.);
    }
    #[test]
    fn threshold() {
        let mut a = Stats {
            limit: Some((true, 10.)),
            ..Stats::default()
        };
        let t = Instant::now();
        assert!(a.add(t, Some(10.)));
        assert!(!a.add(t, Some(11.)));
        assert!(!a.add(t, Some(9.)));
        assert!(a.add(t, Some(11.)));
    }
    #[test]
    fn csv_test() {
        let path = std::env::temp_dir().join(format!("wbt-{}-test.csv", std::process::id()));
        let mut ss = Session::default();
        let mut s = Sample::default();
        s.add("v", "电池", 1, "V", 16.42);
        ss.log(&path).unwrap();
        ss.push(s).unwrap();
        ss.log = None;
        assert!(std::fs::read_to_string(&path).unwrap().contains("16.42"));
        ss.export(&path).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("样本数"));
        std::fs::remove_file(path).unwrap();
    }
}
