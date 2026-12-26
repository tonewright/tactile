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

The Wasm lab uses four-lane SIMD for fabric forces and contact filtering. The pinned Contour version
uses scalar lanes on Wasm, so the small intrinsic adapter lives in `tactile-fabric` behind the
`simd128` target feature. Use Contour on other targets and for the scalar reference. Preserve reduction
order. CI compares the two packaged builds through fold contact, fracture and release.

A grid span of sleeping points can only be skipped for a sleeping triangle. A prefix count of moving
points makes that decision constant time. Mixed spans still test each candidate. The same contacts
and solver sweeps are required on both paths. Sample `Garment::contacts()` on demand for profiling,
since it scans the candidate list.

## Keep simulation time independent of presentation

The fixed path advances one physical substep at 120 Hz. The older 60 Hz live profile did two.
For local grips, the damping age used by the two substeps, sleep counters and the end-of-pair
damage sample have to agree even if the host requests two poses. Restart this phase on grab
or release. In particular, do not reset an already awake point's sleep counter on the second
half of a continuous drag. Keep the 60 Hz reference and check slip, split counts and positions
at shared sample times. A new pointer trajectory can still differ between two samples.

Browser and native hosts own scheduling. Bound pending output and retire positions together with
split events. Under load a renderer can reuse a pose. Avoid an unbounded physics backlog or
increasing the integration interval to catch up. The native adapter shares one thread and maps
serially, leaving the global pool available to other work. The browser uses transferable buffers
and works from a local file without shared memory or isolation headers.

The optional compute probe groups points with no mutual dependencies, including bending and
fold contacts. Its CPU reference uses the same order. Compare against both this reference and the
production hand-first sweep. An accurate parallel kernel can still change cloth behavior through
its ordering. Keep the production path on the CPU until trajectories, contact, failure and
performance have been measured together with the host's rendering workload.

### External sweep ownership

The `compute` feature lets a host wrap a fit in `Compute`. Give the hand input to
`ready()`, then call `prepare` once with record offsets for the current batch. Skip a piece
when the call returns None. Batch pieces of the same knit. While work is pending the only
pose available for mapping is the last committed one, with its matching splits. Copy
positions back into `output` and call `complete(true)`, or call `complete(false)` on failure.
A rejected result finishes the same prediction with the CPU sweep. Retrying the whole tick
would double-count input and the fracture clock. Create a new wrapper for a new fit.

The browser worker owns device scheduling. A batch has one GPU submission, one readback
and no renderer fence. The host can reuse face and bend rows while an unchanged fit has
the same topology. A split adds a point. Repair returns to the intact mesh. Invalidate
the device cache on reset or refit, including a different fit with the same point count.
For a native backend, the next target is to keep predictions, contact generation and
pose mapping on the device so readback is outside the critical path. Keep comparing
trajectories and physical damage as well as dispatch cost.

## Real fabric is a product goal

1. **Calibrate on intact fabric.** Record pinch force, lift, profile, slip onset and recovery against measured
   samples. Include oblique cuffs, tight knees, seam crossings and simultaneous pieces. Compare coarse and
   fine resolutions. The current stocking constants model an opaque knit. The lab's sheer optical treatment
   is illustrative. For calibrated hosiery, couple opacity and directional highlights to material strain.
2. **Support more surfaces.** Separate contact, constraints and material coordinates from the tube builder
   when a second shape needs them. Test a pinned panel and a seam before committing to a general surface API.
   Keep projection, numeric grip input and host ownership reusable outside garments.
3. **Refine fracture.** Compare initiation and crack length across resolutions with measured loads. Test
   surviving strands under tension, seam arrest, detached fragments and persistent damage after reload.
   The current model splits a continuum along knit directions. Individual broken yarn ends are optical.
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
so replay from the original marks.

## Physical fracture lives with the force solve

Only a host able to change its draw topology should opt in. `tactile-fabric` tests the fitted grid
after a local pinch step. Each patch supplies two stretch ratios. Subtract the work of the fitted
preload from the integral of the same linear and cubic tension law used by the solve. For additional
positive strain e and fitted strain w the result is
`e² (K/2 + stiffens (1.5 w² + w e + e²/4))` in joules per square metre. Compression contributes zero.
The most loaded incident triangle drives each direction at a point. Above onset, accumulate excess
relative energy over the material delay. Recover below onset and drop unfinished damage on release.
A pinched patch may slip before failure. The onset values, delay and tip weakening are tuning values.

A split follows a column (wale) under hoop tension or a row (course) under longitudinal tension.
Original grid indices keep their material identity. Duplicate the point, keep its velocity, partition
the incident triangles and their render attachments, and rebuild local mass, stretch, bending and
adjacency rows. Contact pairs are invalidated. The original force solve now moves two separate lips.
One side retains the fingertip. A new grab walks connected neighbors inside its reach. The host can
use the two attachment lists to remove crossing triangles and send the rest anchor to the optional
tear renderer. A texture cannot prescribe a split.

At most 96 initial sites near the hold are sampled. Only loaded tips can continue a run. At most one
split occurs per step, with 45 ms between splits, ten per hold and 64 per garment until repair.
Sampling stops on release. The mesh remains split while the fabric settles. Row updates use a
compact neighborhood and the same constructor as the whole fit. This trades bounded work on a
break for keeping the intact solver's four-lane loop. The bend and mass rows are tested against
a fresh reconstruction. Resetting a torn garment rebuilds its intact weave outside the frame loop.

Grid pitch limits the smallest crack. The embedded surface needs enough vertices on both sides.
The fitted lab removes triangles bridging the lips and rounds their exposed edges. It adds
decorative yarn ends and ladder marks independently. Openings can narrow under relaxation.
The current model has no individual yarn forces, arbitrary crack paths, or saved fracture state.
