#!/bin/sh
# Installs or updates the Gateway on the Raspberry Pi. Started by install.sh as root.
set -eu
cd "$(dirname "$0")"

command -v nft >/dev/null || apt-get install -y nftables
install -m 755 gateway /usr/local/bin/homemesh-gateway
install -d /etc/homemesh
# Settings are never overwritten.
[ -e /etc/homemesh/gateway.toml ] || install -m 644 gateway.toml /etc/homemesh/
install -m 644 homemesh.nft /etc/homemesh/
install -m 644 homemesh.service /etc/systemd/system/

systemctl daemon-reload
systemctl enable homemesh
systemctl restart homemesh
sleep 2
journalctl -u homemesh -n 10 --no-pager -o cat
systemctl is-active homemesh
