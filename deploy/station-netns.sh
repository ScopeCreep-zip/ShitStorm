#!/usr/bin/env bash
set -euo pipefail

action=$1
namespace=$2
host=$3

if [[ $action == stop ]]; then
    if ip link show dev "$host" >/dev/null 2>&1; then
        ip link delete dev "$host"
    fi
    if [[ -e /run/netns/$namespace ]]; then
        ip netns delete "$namespace"
    fi
    exit
fi

host4=$4
guest4=$5
host6=$6
guest6=$7
rules=$8
peer=$host-peer
host_mac=02:00:00:00:00:01
guest_mac=02:00:00:00:00:02

ip netns add "$namespace"
ip netns exec "$namespace" nft --file "$rules"
ip link add "$host" type veth peer name "$peer"
ip link set dev "$peer" netns "$namespace"

# Permanent neighbours keep ARP and IPv6 discovery off these point-to-point links.
sysctl -q -w "net.ipv6.conf.$host.accept_ra=0"
ip link set dev "$host" address "$host_mac" addrgenmode none
ip -n "$namespace" link set dev "$peer" address "$guest_mac" addrgenmode none
ip address add "$host4/30" dev "$host"
ip -6 address add "$host6/126" dev "$host" nodad
ip -n "$namespace" address add "$guest4/30" dev "$peer"
ip -n "$namespace" -6 address add "$guest6/126" dev "$peer" nodad
ip link set dev "$host" up
ip -n "$namespace" link set dev "$peer" up

ip -4 neigh replace "$guest4" lladdr "$guest_mac" nud permanent dev "$host"
ip -6 neigh replace "$guest6" lladdr "$guest_mac" nud permanent dev "$host"
ip -n "$namespace" -4 neigh replace "$host4" lladdr "$host_mac" nud permanent dev "$peer"
ip -n "$namespace" -6 neigh replace "$host6" lladdr "$host_mac" nud permanent dev "$peer"
ip -n "$namespace" -4 route add default via "$host4" dev "$peer"
ip -n "$namespace" -6 route add default via "$host6" dev "$peer"
