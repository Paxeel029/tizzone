# sculta
when: sculta, 3d model, 3d scene, 3d object, in 3d, 3d modeling, 3d print, mechanical part, cad, glb, stl, 3mf, gear, sculpt, modello 3d, scena 3d, oggetto 3d, modellazione 3d, stampa 3d, pezzo meccanico, ingranaggio, scolpire, scolpisci
needs: sculta

- `sculta` is ready to use with the `run` command: it builds 3D models from a short text.
- Write `name.sculta`, then: `sculta eval --scene --critique --out name.glb --render name.png name.sculta`. With `--scene` it exports ALL parts; without it, only the last one. For printing put `units("mm")` at the top and use `--out name.3mf`.
- If a line is wrong the error says which one. More details: `sculta spec`, `sculta spec --topic curves` (also patterns for rich objects, deform, scene, stdlib for screws and joints).
- Z is up, the front faces -Y. `z0=` is the height of the BASE of the part; `at=(x,y,z)` is the position. Add heights to stack: base at z0=0 and 1.5 tall, the part above at z0=1.5.
- One part per line: `name = shape(...) | operation | mat("name", color=(r,g,b), roughness=0.6)`. Colors from 0 to 1. `_name` is only a helper and is not exported.
- Shapes: box(sx,sy,sz) cyl(r,h) cone(r0,r1,h) sphere(r) icosphere(r) ellipsoid(rx,ry,rz) capsule(r,h) torus(R,r) pipe(ro,ri,h) revolve([(r,z),...]) extrude2d([(x,y),...],z0,z1) tube([(x,y,z),...],r=) loft([(z,[(x,y),...]),...]) gear(z,m=,h=,bore=) text3d("T",height=,depth=).
- Operations: add(b) cut(b) intersect(b) bevel(all,0.02,segs=2) shell(t) mirror(x) array(n,(dx,0,0)) radial(n,r=1) move(x,y,z) rot(rx,ry,rz) scale(sx,sy,sz) on(base) smooth().
- Example: `railing = cyl(0.03, 0.5, z0=5) | radial(14, r=0.9) | mat("iron", color=(0.1,0.1,0.1), metallic=0.8)`
- Organic objects: a few `ellipsoid` and `capsule` joined with add, then `subsurf(1)`; `tube` for limbs, tails and cables; `revolve` for vases, bottles, towers.
- PART_INTERSECTION warnings between resting parts are normal. NEAR_GAP or detached parts are not: fix the height.
- Take care of it: real proportions, a small `bevel` on edges, at least three materials, the details that make the subject recognizable.
