"""Parse a Collide shim journal (read-only). Frame: seq u64, ts_us u64, kind u8, len u32, payload.
kind 0 = host -> claude (stdin), 1 = claude -> host (stdout) (observed; see record.md E2)."""
import struct, json, sys

def frames(path):
    data = open(path, 'rb').read()
    i = 0
    while i + 21 <= len(data):
        seq, ts, kind, ln = struct.unpack('>QQBI', data[i:i+21])
        i += 21
        payload = data[i:i+ln]; i += ln
        yield seq, ts, kind, payload

if __name__ == '__main__':
    import collections
    c = collections.Counter()
    for seq, ts, kind, p in frames(sys.argv[1]):
        t = '?'
        try:
            j = json.loads(p); t = j.get('type'); 
            if t in ('control_request','control_response'): t += '/' + (j.get('request',{}).get('subtype') or j.get('response',{}).get('subtype','?'))
        except Exception: t = 'nonjson'
        c[(kind, t)] += 1
    for k, v in sorted(c.items(), key=str): print(k, v)
