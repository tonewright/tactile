# SPDX-License-Identifier: GPL-3.0-or-later
"""A coarse triangle meets two fixed triangles on a wrapped UV seam."""
import struct
from trim import FIXED, stitch


def specimen(binding):
    points = [(0,0), (1,0), (0,1), (.5,0), (0,-1)]
    uv = [(.9,0), (1.1,0), (1,1), (0,0), (0,-1)]
    data = struct.pack("<II", 5, 3)
    data += b"".join(struct.pack("<fff", x,y,0) for x,y in points)
    data += b"".join(struct.pack("<ff", *v) for v in uv)
    data += struct.pack("<9I", 0,1,2, 3,0,4, 1,3,4)
    return data + struct.pack("<5I", FIXED,FIXED,0,binding,FIXED)


result = stitch(specimen(FIXED))
n, m = struct.unpack_from("<II", result)
assert (n,m) == (6,4)
uv = list(struct.iter_unpack("<ff", result[8+n*12:8+n*20]))
faces = list(struct.iter_unpack("<III", result[8+n*20:8+n*20+m*12]))
assert faces[0][1] == faces[1][0]
assert faces[0][2] == faces[1][2]
assert uv[faces[0][1]] == (1,0)
assert uv[faces[2][0]] == (0,0)
assert struct.unpack_from("<II", stitch(specimen(1))) == (5,3)
