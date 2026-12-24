//! Logic of the consensus line of the Status panel: how old the consensus of tor is, against the
//! clock of tor itself; the times of tor.

use super::client::Answer;
use crate::bitcoin::rpc::RpcError;
use crate::util::human::days_from_civil;

/// The consensus tor uses, in seconds from the time of tor: `age` since it was made, and how long
/// it stays fresh and valid, negative once past.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Consensus {
    pub age: i64,
    pub fresh_for: i64,
    pub valid_for: i64,
}

/// How the consensus can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    /// Before `fresh-until`.
    Fresh,
    /// Past `fresh-until`, before `valid-until`: tor should be fetching a new one.
    Valid,
    /// Past `valid-until`: tor builds no new circuits until it gets a new one.
    Expired,
}

impl Consensus {
    pub fn freshness(&self) -> Freshness {
        if self.valid_for < 0 {
            Freshness::Expired
        } else if self.fresh_for < 0 {
            Freshness::Valid
        } else {
            Freshness::Fresh
        }
    }
}

/// Seconds since the Unix epoch of a UTC time of tor: `2026-12-22 01:00:00`,
/// `2026-12-22T01:00:00`, the fraction of a second left out (`01:00:00.123456`).
pub fn parse_time(text: &str) -> Option<i64> {
    let text = text.trim();
    let (date, time) = text.split_once([' ', 'T'])?;
    let time = time.split('.').next()?;
    let numbers = |s: &str, sep: char| -> Option<Vec<i64>> {
        let parts: Option<Vec<i64>> = s.split(sep).map(|n| n.parse().ok()).collect();
        parts.filter(|p| p.len() == 3)
    };
    let (date, time) = (numbers(date, '-')?, numbers(time, ':')?);
    let days = days_from_civil(date[0], date[1], date[2]);
    Some(days * 86_400 + time[0] * 3_600 + time[1] * 60 + time[2])
}

/// The current time of tor, from the reply to `GETINFO current-time/utc`.
pub fn parse_now(answer: &Answer) -> Result<i64, RpcError> {
    let reply = answer.as_ref().map_err(Clone::clone)?;
    let value = reply.value("current-time/utc")?;
    parse_time(value).ok_or_else(|| RpcError::InvalidResponse(format!("current-time/utc: {value}")))
}

/// The consensus from the reply to `GETINFO consensus/valid-after consensus/fresh-until
/// consensus/valid-until`, against `now` of tor; `None` when tor has no consensus yet, which it
/// answers with a 551 error.
pub fn parse_consensus(
    answer: &Answer,
    now: &Result<i64, RpcError>,
) -> Result<Option<Consensus>, RpcError> {
    let reply = match answer {
        Ok(reply) => reply,
        Err(RpcError::Rpc { code: 551, .. }) => return Ok(None),
        Err(e) => return Err(e.clone()),
    };
    let time = |key: &str| -> Result<i64, RpcError> {
        let value = reply.value(key)?;
        parse_time(value).ok_or_else(|| RpcError::InvalidResponse(format!("{key}: {value}")))
    };
    let now = now.clone()?;
    Ok(Some(Consensus {
        age: now - time("consensus/valid-after")?,
        fresh_for: time("consensus/fresh-until")? - now,
        valid_for: time("consensus/valid-until")? - now,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tor::client::Reply;

    fn consensus() -> Answer {
        Ok(Reply::new(&[
            "consensus/valid-after=2026-12-21 22:00:00",
            "consensus/fresh-until=2026-12-21 23:00:00",
            "consensus/valid-until=2026-12-22 01:00:00",
            "OK",
        ]))
    }

    fn now(time: &str) -> Result<i64, RpcError> {
        parse_now(&Ok(Reply::new(&[
            &format!("current-time/utc={time}"),
            "OK",
        ])))
    }

    #[test]
    fn times_of_tor() {
        assert_eq!(parse_time("1970-01-01 00:00:00"), Some(0));
        assert_eq!(parse_time("2026-12-22T01:00:00"), Some(1_797_901_200));
        assert_eq!(parse_time("2026-12-22 01:00:00"), Some(1_797_901_200));
        assert_eq!(parse_time("2026-12-22"), None);
        assert_eq!(parse_time("2026-12-22 01:00"), None);
        assert_eq!(parse_time("1970-01-01T00:01:00.999999"), Some(60));
    }

    #[test]
    fn fresh_valid_and_expired() {
        let consensus = |time| parse_consensus(&consensus(), &now(time)).unwrap().unwrap();
        let fresh = consensus("2026-12-21T22:20:00");
        assert_eq!((fresh.age, fresh.fresh_for), (1_200, 2_400));
        assert_eq!(fresh.freshness(), Freshness::Fresh);
        assert_eq!(
            consensus("2026-12-21T23:00:00").freshness(),
            Freshness::Fresh
        );
        assert_eq!(
            consensus("2026-12-21T23:00:01").freshness(),
            Freshness::Valid
        );
        assert_eq!(
            consensus("2026-12-22T01:00:00").freshness(),
            Freshness::Valid
        );
        let expired = consensus("2026-12-22T22:36:44");
        assert_eq!(expired.freshness(), Freshness::Expired);
        assert_eq!(expired.valid_for, -(21 * 3_600 + 36 * 60 + 44));
    }

    #[test]
    fn no_consensus_yet_or_an_error() {
        let none: Answer = Err(RpcError::Rpc {
            code: 551,
            message: "Could not find consensus".into(),
        });
        let time = now("2026-12-22T10:00:00");
        assert_eq!(parse_consensus(&none, &time), Ok(None));
        let refused: Answer = Err(RpcError::Rpc {
            code: 552,
            message: "Unrecognized key".into(),
        });
        assert!(parse_consensus(&refused, &time).is_err());
        assert!(now("soon").is_err());
        // Without the time of tor the age is unknown.
        assert!(parse_consensus(&consensus(), &now("soon")).is_err());
    }
}
