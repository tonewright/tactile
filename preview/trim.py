# SPDX-License-Identifier: GPL-3.0-or-later
"""Join a fixed stocking foot to a coarser ankle at packaging time."""
import struct
from collections import Counter, defaultdict

FIXED = 0xffffffff


def stitch(data):
    n, m = struct.unpack_from("<II", data)
    if len(data) != 8 + n * 24 + m * 12:
        raise ValueError("Invalid fitted surface")
    points = list(struct.iter_unpack("<fff", data[8:8+n*12]))
    uv = list(struct.iter_unpack("<ff", data[8+n*12:8+n*20]))
    faces = list(struct.iter_unpack("<III", data[8+n*20:8+n*20+m*12]))
    binding = struct.unpack_from(f"<{n}I", data, 8+n*20+m*12)
    edge = lambda a, b: (a, b) if a < b else (b, a)
    ids = {}
    geom = [ids.setdefault(p, i) for i, p in enumerate(points)]
    edges = Counter(edge(geom[a], geom[b]) for tri in faces for a,b in zip(tri, tri[1:]+tri[:1]))
    boundary = defaultdict(set)
    fixed = {geom[i] for i, v in enumerate(binding) if v == FIXED}
    for (a,b), count in edges.items():
        if count == 1 and a != b:
            boundary[a].add(b)
            boundary[b].add(a)

    # A T-junction has a direct edge and a chain of shorter collinear edges.
    # Split the coarse triangle along the chain, preserving the original winding.
    def chain(a, b):
        origin = points[a]
        direction = [y-x for x,y in zip(origin,points[b])]
        length2 = sum(v*v for v in direction)
        if length2 < 1e-14:
            return []
        at, last, path = a, 0, []
        while b not in boundary[at] or at == a:
            choices = []
            for v in boundary[at] - {b}:
                delta = [y-x for x,y in zip(origin,points[v])]
                u = sum(x*y for x,y in zip(direction,delta)) / length2
                if last < u < 1 and sum((x-u*y)**2 for x,y in zip(delta,direction)) < 1e-14:
                    choices.append((u,v))
            if len(choices) != 1:
                return []
            last, at = choices[0]
            path.append((last,at))
        return path if all(i in fixed for _,i in path) else []

    seams = {}
    anchors = set()
    for a in boundary:
        for b in sorted(boundary[a]):
            if a >= b or a not in fixed or b not in fixed:
                continue
            path = chain(a,b)
            if path:
                seams[a,b] = path
                seams[b,a] = [(1-u,i) for u,i in reversed(path)]
                anchors.update((a,b))
    # Duplicate UV vertices may still need different coordinates at a texture wrap.
    # Keep one shared vertex only for coincident position, UV and binding.
    vertices, lookup, by_pos = [], {}, defaultdict(list)
    for i, point in enumerate(geom):
        by_pos[point].append(i)
    def vertex(i, shift=0):
        bind = FIXED if geom[i] in anchors else binding[i]
        coords = (uv[i][0]+shift, uv[i][1])
        key = (geom[i],coords,bind) if bind == FIXED else i
        if key not in lookup:
            lookup[key] = len(vertices)
            vertices.append((points[i],coords,bind))
        return lookup[key]
    result = []
    for tri in faces:
        for a,b,c in (tri, tri[1:]+tri[:1], tri[2:]+tri[:2]):
            path = seams.get((geom[a],geom[b]))
            if not path:
                continue
            prev = vertex(a)
            for u, k in path:
                target = [x+u*(y-x) for x,y in zip(uv[a],uv[b])]
                closest = min(by_pos[k],key=lambda i: sum((x-y)**2 for x,y in zip(uv[i],target)))
                current = vertex(closest, round(target[0]-uv[closest][0]))
                result.append((prev,current,vertex(c)))
                prev = current
            result.append((prev,vertex(b),vertex(c)))
            break
        else:
            result.append(tuple(vertex(i) for i in tri))
    output = bytearray(struct.pack("<II",len(vertices),len(result)))
    for point,_,_ in vertices:
        output.extend(struct.pack("<fff",*point))
    for _,coords,_ in vertices:
        output.extend(struct.pack("<ff",*coords))
    for tri in result:
        output.extend(struct.pack("<III",*tri))
    for _,_,bind in vertices:
        output.extend(struct.pack("<I",bind))
    return bytes(output)
