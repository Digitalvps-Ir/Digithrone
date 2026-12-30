"""Manual Windows test. Sends direct HTTPS requests on the selected adapters."""
import concurrent.futures
import ipaddress
import json
import re
import socket
import ssl
import struct
import subprocess
import sys
import time


def candidates():
    script = """
    $ErrorActionPreference = 'Stop'
    $rows = foreach ($nic in Get-NetAdapter -Physical) {
        if ($nic.Status -ne 'Up') { continue }
        $cfg = Get-NetIPConfiguration -InterfaceIndex $nic.ifIndex
        $gw = $cfg.IPv4DefaultGateway | Select-Object -First 1
        if (!$gw) { continue }
        foreach ($ip in $cfg.IPv4Address) {
            if ($ip.AddressState -eq 'Preferred' -and !$ip.SkipAsSource) {
                [pscustomobject]@{index=$nic.ifIndex; ip=$ip.IPAddress; gateway=$gw.NextHop}
            }
        }
    }
    ConvertTo-Json -InputObject @($rows) -Compress
    """
    raw = subprocess.check_output(["powershell.exe", "-NoProfile", "-NonInteractive",
                                   "-Command", script], timeout=30)
    return [r for r in json.loads(raw) if not ipaddress.IPv4Address(r["ip"]).is_link_local]


def probe(row, host, target):
    started = time.monotonic()
    stage = "bind"
    try:
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
            sock.settimeout(8)
            # Windows IP_UNICAST_IF takes an interface index in network byte order.
            sock.setsockopt(socket.IPPROTO_IP, 31, struct.pack("!I", row["index"]))
            sock.bind((row["ip"], 0))
            stage = "TCP"
            sock.connect((target, 443))
            stage = "TLS"
            with ssl.create_default_context().wrap_socket(sock, server_hostname=host) as tls:
                stage = "HTTP"
                tls.sendall(f"HEAD / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n".encode())
                with tls.makefile("rb") as stream:
                    status = stream.readline(4096).split()
                if len(status) < 2 or not status[0].startswith(b"HTTP/"):
                    raise ValueError("invalid HTTP response")
                code = int(status[1])
                result = f"HTTP {code}"
                ok = 200 <= code < 400
    except (OSError, ValueError) as exc:
        result, ok = f"{stage} {exc}", False
    print(row["index"], row["ip"], host, result, round(time.monotonic() - started, 2), "s")
    return ok


def main():
    rows = candidates()
    if len(sys.argv) == 1:
        for row in rows:
            print(row["index"], row["ip"], row["gateway"])
        print("Usage: windows_uplink_probe.py INDEX_A INDEX_B HOSTNAME")
        return 0
    if len(sys.argv) != 4 or not all(i.isdecimal() for i in sys.argv[1:3]):
        sys.exit("Specify two interface indexes and an HTTPS hostname")
    indexes = list(map(int, sys.argv[1:3]))
    host = sys.argv[3].encode("idna").decode("ascii")
    if len(set(indexes)) != 2 or not re.fullmatch(r"[a-zA-Z0-9.-]+", host):
        sys.exit("Expected distinct interfaces and a valid hostname")
    selected = []
    for index in indexes:
        matches = [r for r in rows if r["index"] == index]
        if len(matches) != 1:
            sys.exit(f"Interface {index} needs exactly one preferred IPv4 address with a gateway")
        selected.append(matches[0])
    if selected[0]["gateway"] == selected[1]["gateway"]:
        print("Shared gateway address. Independent providers are unconfirmed.")
    target = socket.gethostbyname(host)
    print("Individual requests")
    checks = [probe(row, host, target) for row in selected]
    print("Concurrent requests")
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        futures = [pool.submit(probe, row, host, target) for row in selected]
        checks.extend(f.result() for f in futures)
    return int(not all(checks))


if __name__ == "__main__":
    raise SystemExit(main())
