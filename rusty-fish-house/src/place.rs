//! Where the AI reads: on one's own computer, in one's own network or at an
//! outside service. Pure, no network.
//!
//! Decided by Nemesus on 21 November 2026 ("a clear go", translated from
//! German): the card of a profile says where the sentences go. His thought
//! behind it: a room in which no outside service reads along deserves a
//! distinction.
//!
//! The fish judges by the address it sends to, and by that alone. It knows
//! no more, and it claims no more.
//!
//! Named limits:
//! - What runs behind an address the fish does not see. A program on one's
//!   own computer can also pass on what it gets.
//! - Whether a model is open source cannot be read from any address.
//! - In doubt an address counts as outside. A server of one's own on the
//!   internet or an address from a private overlay network therefore appears
//!   as an outside service, although it may belong to the host.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Where the service is to which the fish sends what it wants translated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// This computer: `localhost` or an address that means the computer itself.
    ThisMachine,
    /// The own network: a private address or a name that only the own network
    /// knows.
    OwnNetwork,
    /// Everything else: a service outside.
    Outside,
}

impl Place {
    /// The word under which the place stands in the list of profiles.
    pub fn id(self) -> &'static str {
        match self {
            Place::ThisMachine => "this_machine",
            Place::OwnNetwork => "own_network",
            Place::Outside => "outside",
        }
    }
}

/// Classifies the address of an AI service, for example
/// `https://api.example/v1` or `http://localhost:11434/v1`.
pub fn place_of(address: &str) -> Place {
    let host = host_of(address);
    if host.is_empty() {
        return Place::Outside;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(ip) => place_of_v4(ip),
            IpAddr::V6(ip) => place_of_v6(ip),
        };
    }
    if host == "localhost" || host.ends_with(".localhost") {
        return Place::ThisMachine;
    }
    // Names that only a network of one's own resolves: without a dot ("nas"),
    // or with an ending that does not exist on the internet.
    let own = !host.contains('.')
        || [".local", ".lan", ".internal", ".home.arpa"].iter().any(|end| host.ends_with(end));
    if own { Place::OwnNetwork } else { Place::Outside }
}

fn place_of_v4(ip: Ipv4Addr) -> Place {
    if ip.is_loopback() {
        Place::ThisMachine
    } else if ip.is_private() || ip.is_link_local() {
        Place::OwnNetwork
    } else {
        Place::Outside
    }
}

fn place_of_v6(ip: Ipv6Addr) -> Place {
    // An IPv4 address in IPv6 notation counts as what it is.
    if let Some(v4) = ip.to_ipv4_mapped() {
        return place_of_v4(v4);
    }
    let first = ip.segments()[0];
    if ip.is_loopback() {
        Place::ThisMachine
    } else if first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80 {
        // fc00::/7 are private addresses, fe80::/10 are valid only on the same
        // cable.
        Place::OwnNetwork
    } else {
        Place::Outside
    }
}

/// The hostname from an address, in lower case: without protocol, without
/// login, without port and without path. An IPv6 address without its
/// brackets.
fn host_of(address: &str) -> String {
    let address = address.trim();
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // What stands before an @ is a login, not a computer.
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = if let Some(inner) = host_port.strip_prefix('[') {
        // [::1]:8080
        inner.split(']').next().unwrap_or("")
    } else if host_port.matches(':').count() == 1 {
        // name:port. More than one colon without brackets is IPv6 without a port.
        host_port.split(':').next().unwrap_or("")
    } else {
        host_port
    };
    host.trim_end_matches('.').to_lowercase()
}
