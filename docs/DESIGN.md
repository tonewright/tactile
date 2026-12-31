# Design and verification

See the [integration guide](INTEGRATION.md) for the corresponding Rust calls.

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

## Whole-opening motion

For an upright pull, `WearMotion` reduces each material row to a depth and radius.
It integrates inertia and gravity with implicit local corrections for nonlinear stretch
along and around the limb, bending and contact. Skin friction holds up to the static
limit and uses the sliding coefficient after breakaway. Nonadjacent rows maintain a
layer of axial separation. This approximation excludes inversion and overhanging folds.
All angles share one radial lift and axial displacement. The section contours retain
the angular shape of the support. A small-angle hinge estimates the motion of paired
ribbon ends, with the crossings carried by the band.

The assumed band width, anchor, replay speed, ribbon length and preset material
constants need measurement on a physical sample. Compare the order of gathering,
the hold and the residual displacement after release against a fixed-camera recording.
Use marked rows and a scale to assess displacement and a force measurement to
calibrate friction. A recorded removal that turns the cuff inside out exercises a
different boundary condition.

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
increasing the integration interval to catch up. Each piece advances in input order and maps on the thread
that solved it. The native adapter can share the active set between two persistent threads.
A single active job runs on the clock thread. The second thread sleeps until there is another
independent job. Avoid using the global Rayon pool alongside the game. A serial constructor
keeps the host's thread budget explicit. The paired browser lab uses two Wasm workers with
one clock, one outstanding batch and transferable buffers. No isolation headers are needed.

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

## Rolling an opening

A gather keeps the trim facing out and piles folds below it. A roll turns the trim over and
buries it. Keep both controls. For a roll, guide the active rows around a moving tangent,
using material distance along each column to place successive layers. A bending length under
hoop tension sets the inner radius within the limits of the sample grids. The squared outer
radius grows with thickness times fed length. The fingertip moves just the
sectors it touches. Feed up to 4 mm per substep, carrying excess drag while held.
Releasing removes the guide and wakes the turned layers for friction, contact and elastic
recovery. Regripping an outside layer resumes from the local feed at that sector.

### How the turn travels

Each sector in the [rim model](../crates/fabric/src/cuff.rs) stores wound length and velocity.
The difference of the two neighbouring slopes drives the acceleration. Fitted hoop tension
and areal density set an effective wave speed. Damping, grip and local contact load resist
motion. An untouched section can remain still or continue winding when the hand stops.
Limit the wave step by the narrowest sector and cap it at twelve subdivisions per cloth step.
A half-column identifier keeps the staggered rows and any split copies on the same sector.
This is a reduced model. The cross-section is still guided while held, and the rim model
assumes a continuous opening even if individual grid points have split.

### Pressure under the cuff

Accumulate contact force per sector using the solved contact pressure times patch area.
Keep the last contribution of sleeping points. Omitting them makes the skin recover while
a tight stationary roll still rests on it. Smooth the load per unit width with the two
neighbours. Use a saturating response with a 4.5 mm limit, 24 N/m half-response and a
35 ms relaxation time. The signed profile has a central indentation and two small raised
shoulders within 45 mm. Apply it to the collision floor and grip targets on the next step.
This local approximation does not simulate a volume of soft tissue. The currently loaded
sector is tracked in material coordinates and can drift from skin contact under strong shear.

The native worker publishes a pair of floats per sector alongside the pose. Knit Studio
recycles the transfer buffers, bakes support coordinates at fit time and samples the same
profile in its vertex shader. Fine sends 384 extra bytes per active rolled piece and Light
sends 256. A rigid host can omit this path. No new solve thread or draw pass is needed.

### Visual checks on the earlier whole-opening guide (90a7ed9)

Compare the rolled edge at the middle of the visible leg with the width of the leg directly
below it. This rough image ratio helps compare photos at different scales.

* [Delp's sequence](https://delpstockings.com/collections/garters/products/roll-garters)
  shows the ribbing disappearing as the edge turns outward around an elastic garter. The blue
  ridge grows from roughly a tenth of the leg width to about a fifth below the knee. The
  finished edge sits obliquely with little bunching below.
* [SiSi Attitude 20 denier](https://modamerceria.com/gb/knee-highs-and-socks/1977-attitude-20den-elegant-and-comfortable-sheer-socks-with-roll-top-and-sandal-toe.html)
  shows a very narrow curl on a raw sheer edge. This is a useful check on the direction of
  material response. It has much less fabric in the curl than a fully rolled lace welt.
* In the fitted Fine lace replay at cuff zoom, the central band grows from roughly 25 pixels
  on a 230 pixel leg to 36 on 200 while held. It spreads to about 42 on 200 at rest.
  In the synthetic Fine tube test, peak lift above the limb at the grip grows from 7.4 to
  11.0 mm for sheer and 8.8 to 14.1 mm for lace between ticks 30 and 90 of the same pull.

These are qualitative checks. The specimens differ in construction, camera angle and travel.
The photos do not establish timing or forces. The turn is assisted and can look too regular.
Those captures used a rigid leg. There is no separate elastic garter, and grid contact can miss thin layers.
A calibrated test would track marked rows on the same stocking through pull and release.

### Checks for this version

In the synthetic Fine lace tube with a 15 N grip, advancing 1.35 mm each tick moved
the grabbed edge about 15 mm in the first 100 ms. The opposite edge moved less than
1 mm. At 750 ms the edge positions were about 124 and 88 mm down the limb. Peak
indentation in the grabbed sector measured about 2.3 mm then and 3.5 mm after
release and settling. These are simulation observations. The tests allow variation
between grids, require the far side to follow, and check regripping and unwinding.

Keep this version focused on fitted tubes. The next integration check is a recorded
two-piece pull in the target host with the wearer moving. Verify synchronization of
garment and support poses, release and regrip across a delayed frame, and the cost
of mapping and uploading both pieces. Compare Light and Fine against the same
no-cloth run. Before claiming physical fidelity, film marked rows on an unsupported
stocking and measure the rate of turn, diameter, indentation and recovery. Use those
measurements to tune the guide and contact response. General panels, full tissue
mechanics and yarn-scale tearing can follow separately.
