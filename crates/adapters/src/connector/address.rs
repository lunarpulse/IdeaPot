// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The network address policy of an online connection: which resolved
//! addresses a fetch may connect to. Pure; every resolved address of a name
//! must pass, so one blocked answer refuses the whole name (DNS-rebinding
//! style answers mixing a public and an internal address are refused).
//!
//! Always refused (both policies): IPv4 `0.0.0.0/8`, loopback `127/8`,
//! link-local `169.254/16` (cloud metadata `169.254.169.254` included),
//! shared address space `100.64/10`, multicast `224/4`, reserved `240/4`,
//! `168.63.129.16`; IPv6 anything outside global unicast `2000::/3` (so `::`,
//! `::1`, link-local, site-local, multicast, `100::/64`, NAT64 `64:ff9b::/96`
//! and `64:ff9b:1::/48`) other than unique-local addresses under the
//! `private` policy, plus 6to4 `2002::/16`, Teredo `2001::/32` and
//! `fd00:ec2::254`. IPv4-mapped and IPv4-compatible IPv6 addresses are judged
//! as the IPv4 address they carry. The `public` policy additionally refuses
//! `10/8`, `172.16/12`, `192.168/16`, `192.0.0.0/24`, `192.0.2.0/24`,
//! `198.18/15`, `198.51.100/24`, `203.0.113/24`, `192.88.99/24`, unique-local
//! `fc00::/7` and documentation `2001:db8::/32`.

use ideapot_application::connectors_config::NetworkPolicy;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Whether a fetch under `policy` may connect to `ip`.
pub fn ip_allowed(ip: IpAddr, policy: NetworkPolicy) -> bool {
    match ip {
        IpAddr::V4(v4) => v4_allowed(v4, policy),
        IpAddr::V6(v6) => v6_allowed(v6, policy),
    }
}

fn v4_allowed(ip: Ipv4Addr, policy: NetworkPolicy) -> bool {
    let [a, b, c, _] = ip.octets();
    let always_refused = a == 0
        || a == 127
        || (a == 169 && b == 254)
        || (a == 100 && (64..=127).contains(&b))
        || a >= 224
        || ip == Ipv4Addr::new(168, 63, 129, 16);
    if always_refused {
        return false;
    }
    match policy {
        NetworkPolicy::Private => true,
        NetworkPolicy::Public => {
            !(a == 10
                || (a == 172 && (16..=31).contains(&b))
                || (a == 192 && b == 168)
                || (a == 192 && b == 0 && c == 0)
                || (a == 192 && b == 0 && c == 2)
                || (a == 198 && (b == 18 || b == 19))
                || (a == 198 && b == 51 && c == 100)
                || (a == 203 && b == 0 && c == 113)
                || (a == 192 && b == 88 && c == 99))
        }
    }
}

fn v6_allowed(ip: Ipv6Addr, policy: NetworkPolicy) -> bool {
    // IPv4-mapped (`::ffff:a.b.c.d`) and IPv4-compatible (`::a.b.c.d`) forms
    // are the IPv4 address they carry, including `::` and `::1`.
    if let Some(v4) = ip.to_ipv4() {
        return v4_allowed(v4, policy);
    }
    let segments = ip.segments();
    if ip == Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254) {
        return false;
    }
    // Unique-local fc00::/7: internal networks only.
    if segments[0] & 0xfe00 == 0xfc00 {
        return policy == NetworkPolicy::Private;
    }
    // Everything else must be global unicast 2000::/3 and not a transition,
    // tunnelling or documentation prefix.
    if segments[0] & 0xe000 != 0x2000 {
        return false;
    }
    let is_6to4 = segments[0] == 0x2002;
    let is_teredo = segments[0] == 0x2001 && segments[1] == 0;
    let is_documentation = segments[0] == 0x2001 && segments[1] == 0x0db8;
    !(is_6to4 || is_teredo || is_documentation)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (address, allowed under `public`, allowed under `private`)
    const TABLE: &[(&str, bool, bool)] = &[
        // Global unicast IPv4 is fine under both.
        ("93.184.216.34", true, true),
        ("8.8.8.8", true, true),
        ("1.1.1.1", true, true),
        ("172.15.255.255", true, true),
        ("172.32.0.1", true, true),
        ("100.63.255.255", true, true),
        ("100.128.0.1", true, true),
        ("223.255.255.255", true, true),
        // Internal ranges: only the private policy.
        ("10.0.0.1", false, true),
        ("10.255.255.255", false, true),
        ("172.16.0.1", false, true),
        ("172.31.255.255", false, true),
        ("192.168.0.1", false, true),
        ("192.168.255.255", false, true),
        ("192.0.0.1", false, true),
        ("192.0.2.1", false, true),
        ("198.18.0.1", false, true),
        ("198.19.255.255", false, true),
        ("198.51.100.1", false, true),
        ("203.0.113.1", false, true),
        ("192.88.99.1", false, true),
        // Never allowed.
        ("0.0.0.0", false, false),
        ("0.1.2.3", false, false),
        ("127.0.0.1", false, false),
        ("127.255.255.255", false, false),
        ("169.254.0.1", false, false),
        ("169.254.169.254", false, false),
        ("169.254.170.2", false, false),
        ("100.64.0.1", false, false),
        ("100.127.255.255", false, false),
        ("224.0.0.1", false, false),
        ("239.255.255.255", false, false),
        ("240.0.0.1", false, false),
        ("255.255.255.255", false, false),
        ("168.63.129.16", false, false),
        // IPv6.
        ("2606:4700:4700::1111", true, true),
        ("2001:4860:4860::8888", true, true),
        ("fc00::1", false, true),
        ("fd12:3456:789a::1", false, true),
        ("fdff:ffff::1", false, true),
        ("fd00:ec2::254", false, false),
        ("fd00:ec2::253", false, true),
        ("2001:db8::1", false, false),
        ("::", false, false),
        ("::1", false, false),
        ("fe80::1", false, false),
        ("febf::1", false, false),
        ("fec0::1", false, false),
        ("ff02::1", false, false),
        ("100::1", false, false),
        ("64:ff9b::808:808", false, false),
        ("64:ff9b::7f00:1", false, false),
        ("64:ff9b:1::1", false, false),
        ("2002:7f00:1::1", false, false),
        ("2002:a9fe:a9fe::1", false, false),
        ("2001:0:4136:e378:8000:63bf:3fff:fdd2", false, false),
        ("4000::1", false, false),
        ("8000::1", false, false),
        ("e000::1", false, false),
        // IPv4-mapped and IPv4-compatible judge the carried IPv4 address.
        ("::ffff:93.184.216.34", true, true),
        ("::ffff:127.0.0.1", false, false),
        ("::ffff:169.254.169.254", false, false),
        ("::ffff:10.0.0.1", false, true),
        ("::ffff:192.168.1.1", false, true),
        ("::ffff:168.63.129.16", false, false),
        ("::127.0.0.1", false, false),
        ("::10.0.0.1", false, true),
        ("::7f00:1", false, false),
    ];

    #[test]
    fn address_table_holds_for_both_policies() {
        for (text, public, private) in TABLE {
            let ip: IpAddr = text.parse().unwrap_or_else(|_| panic!("{text}"));
            assert_eq!(
                ip_allowed(ip, NetworkPolicy::Public),
                *public,
                "public {text}"
            );
            assert_eq!(
                ip_allowed(ip, NetworkPolicy::Private),
                *private,
                "private {text}"
            );
        }
    }

    #[test]
    fn the_public_policy_is_never_looser_than_the_private_one() {
        for (text, public, private) in TABLE {
            assert!(!*public || *private, "{text}: public implies private");
        }
    }
}
