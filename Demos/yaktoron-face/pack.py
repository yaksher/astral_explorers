"""Embed the validated original export losslessly using the standard library."""
import base64
import gzip
import hashlib
from pathlib import Path
import sys

SHA256 = "0036ec8948a226074454f93bd87a7c5f43b1af8b158a2673049d365a71f10c29"
payload = Path(sys.argv[1]).read_bytes()
if len(payload) != 11_120_492 or hashlib.sha256(payload).hexdigest() != SHA256:
    raise SystemExit("Input does not match the validated 30-toml-glb export")
encoded = base64.b64encode(gzip.compress(payload, compresslevel=9, mtime=0)).decode("ascii")
out = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(__file__).with_name("face-data.js")
out.write_text("globalThis.YAKTORON_GZIP = [\n" +
               "".join(f'  "{encoded[i:i+120]}",\n' for i in range(0, len(encoded), 120)) +
               "].join('');\n")
