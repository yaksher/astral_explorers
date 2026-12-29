# Frozen strike audit inputs

The unit of observation is `case,step,owner,index` on the ordinary path, in file order. Match `stage` and `end_s=time_s` exactly in the two streams. The named section and source travel with the material through a remap. Keep the released tank's fore and aft halves distinct. Keep same-time poses on both sides of a cut, response or terrain edit. Exclude `scope=free` and shortened `stage=target` from motion samples. For each original contact reference use the local free upper crossing plus 1/60 and 2/60 s. Show the achieved bracketing epochs and the response separately.

The regression anchors in [the 451/452 reference](../../high-speed/ground/reports/) are normal steps 995/996 across an accepted-to-motion radial sign change on revision 3 and 1009/1010 at 0.0063340512774210074 s, plus oblique steps 824/825 at 0.0022443832673982394 s and 826 at 0.0022475961891135353 s. Compare every edit. An arm with changed dynamics retains its own event IDs and epochs.

Each posed solid is a filled circular frustum. Form U by crossing the axis with the least aligned Cartesian basis vector, normalizing, then take V = axis × U. Use the same material sampling rule on all arms and terrain snapshots, irrespective of solver clearance. This is a per-pose grid. Axial roll and basis changes preclude treating like indices as particle tracks. The angle of point i on a ring of N is 2π(i + 0.375)/N from U toward V. IDs comprise the ring name, zero-based ring index and zero-based point index.

| Ring name | Axial fractions from base | Fractions of radius | Points per ring |
|---|---|---|---|
| center | 0, 1 | 0 | 1 |
| rim | 0, 1 | 1 | 257 |
| cap | 0, 1 | 0.25, 0.5, 0.875, 0.98 | 33 |
| side | 0.02, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 0.98 | 1 | 33 |

Number cap rings base first, radii ascending on each cap. Linearly interpolate both radius and axial position on the side. This gives 1,077 independent sites per solid. Also separately query the legacy recorded extremum and the local patch witness for calibration. They do not replace any independent site. Repeated identical bed/pose/epoch evaluations can share results. Evaluate the full edited bed and high-energy substrate on identical rays and distinguish a frozen contact selection from an instantaneous reconstruction. The sampled minimum is an upper bound on minimum signed radial clearance. A negative value gives a witnessed submerged point. Its magnitude is radial submergence. A shortest separating translation may be smaller.

Deadline-specific surface enclosures and between-sample diagnostics are separate from this fixed grid. No new live physics step, control, replay field or clock is introduced.
