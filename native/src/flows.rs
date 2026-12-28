use super::*;
use std::collections::BTreeMap;
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Flow {
    pub from: String,
    pub to: String,
    pub a: Vec2,
    pub b: Vec2,
    pub value: Option<f64>,
    pub source: String,
    pub period: String,
    pub unit: String,
}
pub(super) const HEADER: &str = "from,to,x1,y1,x2,y2,value,source,period,unit";
fn fields(line: &str) -> Result<Vec<String>, String> {
    let mut out = vec![];
    let mut field = String::new();
    let mut quoted = false;
    let mut closed = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                    closed = true;
                }
            } else {
                field.push(c);
            }
        } else if c == ',' {
            out.push(field.trim().to_owned());
            field.clear();
            closed = false;
        } else if c == '"' && field.is_empty() && !closed {
            quoted = true;
        } else if c == '"' || closed && !c.is_whitespace() {
            return Err("Ошибка кавычек CSV".into());
        } else {
            field.push(c);
        }
    }
    if quoted {
        return Err("Незакрытые кавычки".into());
    }
    out.push(field.trim().to_owned());
    Ok(out)
}
pub(super) fn parse(text: &str) -> Result<Vec<Flow>, String> {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next() != Some(HEADER) {
        return Err(format!("Ожидается {HEADER}"));
    }
    let mut coords = BTreeMap::new();
    let mut rows = Vec::new();
    for (i, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let err = format!("Ошибка строки матрицы {}", i + 2);
        let f = fields(line).map_err(|e| format!("{err}: {e}"))?;
        if f.len() != 10 || [0, 1, 7, 8, 9].iter().any(|&j: &usize| f[j].is_empty()) || f[0] == f[1]
        {
            return Err(err);
        }
        let num = |j: usize| {
            f[j].parse::<f32>()
                .ok()
                .filter(|x| x.is_finite() && x.abs() < 1e7)
                .ok_or_else(|| err.clone())
        };
        let a = Vec2::new(num(2)?, num(3)?);
        let b = Vec2::new(num(4)?, num(5)?);
        if a == b {
            return Err(err);
        }
        for (key, p) in [(&f[0], a), (&f[1], b)] {
            if coords.insert(key.clone(), p).is_some_and(|q| q != p) {
                return Err(format!("{err} — разные координаты для {key}"));
            }
        }
        let value = if f[6].is_empty() {
            None
        } else {
            Some(
                f[6].parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && *n >= 0.)
                    .ok_or(err)?,
            )
        };
        rows.push(Flow {
            from: f[0].clone(),
            to: f[1].clone(),
            a,
            b,
            value,
            source: f[7].clone(),
            period: f[8].clone(),
            unit: f[9].clone(),
        });
    }
    if rows.is_empty() {
        return Err("Пустая матрица".into());
    }
    Ok(rows)
}
impl Flow {
    pub fn group(&self) -> (&str, &str, &str) {
        (&self.source, &self.period, &self.unit)
    }
}
#[derive(Default)]
pub(super) struct Pair {
    pub rows: usize,
    pub sum: f64,
    pub missing: usize,
    pub zero: usize,
    pub index: usize,
}
pub(super) fn totals(rows: &[Flow], group: usize) -> BTreeMap<(&str, &str), Pair> {
    let mut map = BTreeMap::new();
    let Some(active) = rows.get(group) else {
        return map;
    };
    for (i, row) in rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.group() == active.group())
    {
        let p = map
            .entry((row.from.as_str(), row.to.as_str()))
            .or_insert_with(Pair::default);
        p.rows += 1;
        p.index = i;
        match row.value {
            Some(v) => {
                p.sum += v;
                if v == 0. {
                    p.zero += 1
                }
            }
            None => p.missing += 1,
        }
    }
    map
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directional_totals_and_missing() {
        let rows = parse(include_str!("../examples/access.csv")).unwrap();
        let pairs = totals(&rows, 0);
        assert_eq!(pairs[&("Парк", "Узел")].sum, 160.);
        assert_eq!(pairs[&("Узел", "Парк")].sum, 55.);
        assert_eq!(pairs[&("Школа", "Узел")].zero, 1);
        assert_eq!(pairs[&("Школа", "Парк")].missing, 1);
        assert_eq!(pairs.values().map(|p| p.sum).sum::<f64>(), 310.);
        assert!(totals(&[], 0).is_empty());
    }
    #[test]
    fn split_periods_and_validate() {
        let rows=parse(&format!("{HEADER}\nA,B,0,1,1,2,3,\"Survey, east\",am,bikes\nA,B,0,1,1,2,5,\"Survey, east\",pm,bikes")).unwrap();
        assert_eq!(totals(&rows, 0)[&("A", "B")].sum, 3.);
        assert_eq!(totals(&rows, 1)[&("A", "B")].sum, 5.);
        for bad in ["-3", "NaN", "inf", "unknown"] {
            assert!(parse(&format!("{HEADER}\nA,B,0,1,2,3,{bad},x,y,z")).is_err());
        }
    }
}
