# 3d-web
when: three.js, threejs, webgl, shader, glsl, r3f, 3d in the browser, 3d nel browser

- Without the network three.js does not load. If the folder has no local copy, ask the user to turn the network on with /net, or use plain WebGL2 or a 2D canvas with a hand-written projection.
- three.js is made of modules: `<script type="importmap">` and `import * as THREE from 'three'`. No old versions with a global `THREE`.
- Minimum to see something: camera away from the origin, one directional and one ambient light, `renderer.setSize`, `setAnimationLoop`. Black screen = camera inside the object, no light or wrong material.
- `setPixelRatio(Math.min(devicePixelRatio,2))`. Update camera and renderer on resize.
- Many identical objects: `InstancedMesh`. Dispose of the geometries and materials you remove.
- Shaders: declare the precision, avoid division by zero, read compile errors with `getShaderInfoLog`.
