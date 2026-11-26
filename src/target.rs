use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;

use ipnet::IpNet;
use thiserror::Error;

pub const DEFAULT_MAX_TARGETS: usize = 65_536;

#[derive(Debug, Error)]
pub enum TargetError {
    #[error("no target specified")]
    Empty,
    #[error("target expansion limit must be greater than zero")]
    ZeroLimit,
    #[error("target contains whitespace: {0:?}")]
    InvalidHostname(String),
    #[error("invalid IP address in {spec:?}: {message}")]
    InvalidAddress { spec: String, message: String },
    #[error("invalid CIDR {0:?}")]
    InvalidCidr(String),
    #[error("invalid target range {0:?}")]
    InvalidRange(String),
    #[error("{actual} targets exceed the configured limit of {limit}")]
    TooMany { actual: u128, limit: usize },
    #[error("no valid targets found in {0}")]
    EmptyFile(String),
    #[error("cannot read targets from {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid target on line {line} of {path}: {source}")]
    FileEntry {
        path: String,
        line: usize,
        #[source]
        source: Box<TargetError>,
    },
}

pub fn expand_targets(input: &str, limit: usize) -> Result<Vec<String>, TargetError> {
    if limit == 0 {
        return Err(TargetError::ZeroLimit);
    }
    let input = input.trim();
    if input.is_empty() {
        return Err(TargetError::Empty);
    }

    let expanded = if Path::new(input).is_file() {
        expand_target_file(input, limit)?
    } else {
        expand_single(input, limit)?
    };

    let mut seen = HashSet::new();
    let mut targets = Vec::new();
    for target in expanded {
        if seen.insert(target.clone()) {
            targets.push(target);
            if targets.len() > limit {
                return Err(TargetError::TooMany {
                    actual: targets.len() as u128,
                    limit,
                });
            }
        }
    }
    if targets.is_empty() {
        return Err(TargetError::Empty);
    }
    Ok(targets)
}

fn expand_target_file(path: &str, limit: usize) -> Result<Vec<String>, TargetError> {
    let file = File::open(path).map_err(|source| TargetError::Io {
        path: path.to_owned(),
        source,
    })?;
    let mut targets = Vec::new();
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let line_number = index + 1;
        let line = line.map_err(|source| TargetError::Io {
            path: path.to_owned(),
            source,
        })?;
        let entry = line.trim();
        if entry.is_empty() || entry.starts_with('#') {
            continue;
        }
        let mut expanded =
            expand_single(entry, limit).map_err(|source| TargetError::FileEntry {
                path: path.to_owned(),
                line: line_number,
                source: Box::new(source),
            })?;
        targets.append(&mut expanded);
        if targets.len() > limit {
            return Err(TargetError::TooMany {
                actual: targets.len() as u128,
                limit,
            });
        }
    }
    if targets.is_empty() {
        return Err(TargetError::EmptyFile(path.to_owned()));
    }
    Ok(targets)
}

fn expand_single(spec: &str, limit: usize) -> Result<Vec<String>, TargetError> {
    if spec.contains('/') {
        return expand_cidr(spec, limit);
    }
    if let Some((left, right)) = spec.split_once('-') {
        let full_range = right.parse::<IpAddr>().is_ok();
        let short_range = looks_like_ipv4(left)
            && !right.is_empty()
            && right.chars().all(|character| character.is_ascii_digit());
        if full_range || short_range {
            return expand_range(spec, left, right, limit);
        }
    }
    validate_single(spec)
}

fn validate_single(spec: &str) -> Result<Vec<String>, TargetError> {
    if spec.is_empty() || spec.chars().any(char::is_whitespace) {
        return Err(TargetError::InvalidHostname(spec.to_owned()));
    }
    if looks_like_ipv4(spec) {
        spec.parse::<Ipv4Addr>()
            .map_err(|error| TargetError::InvalidAddress {
                spec: spec.to_owned(),
                message: error.to_string(),
            })?;
    }
    Ok(vec![spec.to_owned()])
}

fn looks_like_ipv4(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

fn expand_range(
    spec: &str,
    left: &str,
    right: &str,
    limit: usize,
) -> Result<Vec<String>, TargetError> {
    if let Ok(end) = right.parse::<IpAddr>() {
        let start = left
            .parse::<IpAddr>()
            .map_err(|_| TargetError::InvalidRange(spec.to_owned()))?;
        if std::mem::discriminant(&start) != std::mem::discriminant(&end) {
            return Err(TargetError::InvalidRange(spec.to_owned()));
        }
        return expand_ip_range(ip_to_u128(start), ip_to_u128(end), start, limit);
    }

    let base = left
        .parse::<Ipv4Addr>()
        .map_err(|_| TargetError::InvalidRange(spec.to_owned()))?;
    let end_octet = right
        .parse::<u8>()
        .map_err(|_| TargetError::InvalidRange(spec.to_owned()))?;
    let start = u32::from(base);
    let mut end = u32::from(base) as u128;
    end = (end & !0xff) + u128::from(end_octet);
    expand_ip_range(u128::from(start), end, IpAddr::V4(base), limit)
}

fn expand_ip_range(
    start: u128,
    end: u128,
    family: IpAddr,
    limit: usize,
) -> Result<Vec<String>, TargetError> {
    if start > end {
        return Err(TargetError::InvalidRange(format!(
            "{}-{}",
            u128_to_ip(start, family.is_ipv4()),
            u128_to_ip(end, family.is_ipv4())
        )));
    }
    let count = end - start + 1;
    ensure_within_limit(count, limit)?;
    Ok((start..=end)
        .map(|value| u128_to_ip(value, family.is_ipv4()).to_string())
        .collect())
}

fn expand_cidr(spec: &str, limit: usize) -> Result<Vec<String>, TargetError> {
    let network: IpNet = spec
        .parse()
        .map_err(|_| TargetError::InvalidCidr(spec.to_owned()))?;
    let family = network.network();
    let mut start = ip_to_u128(network.network());
    let mut end = ip_to_u128(network.broadcast());

    if family.is_ipv4() && network.prefix_len() <= 30 {
        start += 1;
        end -= 1;
    }
    let count = end
        .checked_sub(start)
        .and_then(|difference| difference.checked_add(1))
        .unwrap_or(u128::MAX);
    ensure_within_limit(count, limit)?;

    let mut targets = Vec::with_capacity(count as usize);
    let mut current = start;
    loop {
        targets.push(u128_to_ip(current, family.is_ipv4()).to_string());
        if current == end {
            break;
        }
        current += 1;
    }
    Ok(targets)
}

fn ensure_within_limit(count: u128, limit: usize) -> Result<(), TargetError> {
    if count > limit as u128 {
        Err(TargetError::TooMany {
            actual: count,
            limit,
        })
    } else {
        Ok(())
    }
}

fn ip_to_u128(address: IpAddr) -> u128 {
    match address {
        IpAddr::V4(address) => u128::from(u32::from(address)),
        IpAddr::V6(address) => u128::from(address),
    }
}

fn u128_to_ip(value: u128, ipv4: bool) -> IpAddr {
    if ipv4 {
        IpAddr::V4(Ipv4Addr::from(value as u32))
    } else {
        IpAddr::V6(Ipv6Addr::from(value))
    }
}
