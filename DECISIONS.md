# Design and verification

## The solver has no knowledge of the application

A host supplies geometry, picks the nearest visible eligible surface, converts coordinates and owns the
lifetime of the binding. Keep identities, palette allocation, serialization and uploads there. An offline
tool can consume the opening, path and sections without a graphics context. Use the same Contour revision
where data crosses the boundary. Stabilize iteration order where a result enters a baked digest.

The inexpensive chain consumes rest distances. Detailed fabric instead maps render vertices to an
independent triangular knit grid. This keeps simulation resolution independent of mesh density. The
solver uses local implicit vertex solves, friction with the fitted surface, contact between folds,
and sleeping. Its authored-to-simulated mapping is reused. Keep fitting off the frame path. Avoid
mapping and uploading sleeping pieces. The current two models share geometric meaning and differ
in what motion they can reproduce. A chain cannot express an outward pinch.

## Performance is part of the interface

Measure fitting once, then step, output mapping, upload, draw, and the time from input to visible motion
separately. Report both median and p95 on the same machine, build, thread count, specimen and trajectory.
Include an edge drag, side drag, held still, first frame after release and settled cost. Capture the number
of active points and contact pairs before deciding between a sparse CPU update and a different backend.
A 60 Hz host has 16.67 ms for the entire frame. Each host must set its cloth allowance inside that budget.
Only adopt a cheaper setting after comparing lift, residual offset, fold profile and penetration using the
same motion. Preserve a deterministic CPU reference for future accelerated paths.

## Real fabric is a product goal

1. **Calibrate on intact fabric.** Record pinch force, lift, profile, slip onset and recovery against measured
   samples. Include oblique cuffs, tight knees, seam crossings and simultaneous pieces. Compare coarse and
   fine resolutions. The current stocking constants model an opaque knit. The lab's sheer optical treatment
   is illustrative. For calibrated hosiery, couple opacity and directional highlights to material strain.
2. **Support more surfaces.** Separate contact, constraints and material coordinates from the tube builder
   when a second shape needs them. Test a pinned panel and a seam before committing to a general surface API.
   Keep projection, numeric grip input and host ownership reusable outside garments.
3. **Make damage physical.** The current intact grid and fixed vertex mapping cannot open a hole. Add
   direction-dependent strain history, fracture energy and local connectivity changes. Track stable material
   coordinates, split attachments and rebuild affected contact neighborhoods and render triangles. Test that
   a run propagates along the knit, stops when unloaded, leaves surviving strands under tension, and stays
   open after release and reload. Bound topology work and test it across resolutions.
4. **Take it into hosts.** Drive the same recorded interaction in the lab, editor and runtime. Verify pose
   changes, dropped frames, repeated grabs, persistent damage and performance under other rendering loads.
   Require a host that can update topology for actual tears. Pre-authored visual damage stages remain
   a separate host feature.

## A break belongs to the material

An authored hole and a simulated break can both emit a mark anchored on the rest surface.
A host picks the visible deformed triangle and takes its barycentric coordinates back to the
rest mesh. Store the piece identity, rest anchor, sizes, seed and event order with the mesh
revision. Mapping to a different rest mesh needs explicit rebinding. UVs serve only for drawing.
The current projection chooses the nearest rest triangle. Closely stacked or overlapping
surfaces should have separate damage maps.

The optional tear crate fits the direction of stitch columns on a welded mesh with Contour's
sparse solve. Batch generation serves switch-driven authoring. Interactive generation reuses
the fit and accumulates the widest openings. It returns the changed texels' bounding rectangle
for upload. A seam can make that rectangle large. Mip filtering and quantization lose information,
so replay from the original marks. A physically changing surface will need stable material
identifiers independent of render vertices, directional failure and actual constraint changes.
It can send new marks to this layer while owning connectivity and strain history separately.
Do not infer broken constraints from texels or run the direction solve per frame.
