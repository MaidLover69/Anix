//! The episode list the commands take: `1`, `1,2,3`, `1-5`, `1-3,7` or `all`. One parser for
//! `play -e`, `d -e` and the new-episodes picker.

/// The biggest episode number accepted; keeps a typo like `1-99999999` from allocating a list.
pub const MAX_EPISODE: u32 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Episodes {
    /// Every episode the title has (resolved once the last one is known).
    All,
    /// Whole episode numbers in the order given, each once.
    List(Vec<u32>),
}

impl Episodes {
    /// The numbers to play. `All` needs the last episode; without one it has nothing to give.
    pub fn resolve(&self, last: Option<u32>) -> Vec<u32> {
        match self {
            Episodes::List(list) => list.clone(),
            Episodes::All => (1..=last.unwrap_or(0)).collect(),
        }
    }
}

fn number(word: &str) -> Result<u32, String> {
    match word.trim().parse::<u32>() {
        Ok(n) if (1..=MAX_EPISODE).contains(&n) => Ok(n),
        _ => Err(format!("'{}' is not an episode number (1-{})", word.trim(), MAX_EPISODE)),
    }
}

/// Parses an episode list; the error says what is wrong in English (the caller adds the usage line).
pub fn parse(spec: &str) -> Result<Episodes, String> {
    let spec = spec.trim();
    if spec.eq_ignore_ascii_case("all") {
        return Ok(Episodes::All);
    }
    if spec.is_empty() {
        return Err("the episode list is empty".to_string());
    }
    let mut list: Vec<u32> = Vec::new();
    for part in spec.split(',') {
        let (first, last) = match part.split_once('-') {
            Some((a, b)) => (number(a)?, number(b)?),
            None => {
                let n = number(part)?;
                (n, n)
            }
        };
        if first > last {
            return Err(format!("'{}' runs backwards", part.trim()));
        }
        for n in first..=last {
            if !list.contains(&n) {
                list.push(n);
            }
        }
    }
    Ok(Episodes::List(list))
}
