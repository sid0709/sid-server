mod fuzz;
mod parse;
mod policy;
mod ranges;

use super::*;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn target(text: &str) -> Result<Target, Refusal> {
    parse_authority(text, None)
}

fn policy() -> Policy {
    Policy {
        allowed_ports: vec![80, 443],
        allow_private: false,
    }
}
