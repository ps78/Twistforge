// A fine surface grain for the piece materials, so plastic and stickers read as slightly textured
// rather than polished. It is procedural: the meshes carry no texture coordinates, and noise of
// the piece's own (home) position needs none, has no file to fetch, and stays on the piece as it
// turns. The grain tilts the shading normal a little (a bump) and varies the roughness; the
// clearcoat keeps the smooth normal, as a lacquer over a textured surface would.

import type * as THREE from "three";

/** How strongly a material is grained. */
export interface GrainOptions {
  /** The slope of the bumps: 0.1 is barely there, 0.4 is a coarse matte. */
  bump: number;
  /** How far the roughness wanders either side of the material's own, as a fraction of it. */
  roughness: number;
}

/**
 * The size of the grain, shared by every grained material of a view: noise cells per unit of
 * puzzle space. The view sets it from the piece size, so a big cube's small pieces get a finer
 * grain and every puzzle looks made of the same plastic.
 */
export type GrainScale = { value: number };

/** Value noise in three dimensions, two octaves, and the bump that perturbs a normal by it. */
const NOISE = /* glsl */ `
varying vec3 vGrainPos;
uniform float grainScale;

/** A pseudo-random number in [0, 1) for each integer lattice point. */
float grainHash(vec3 p) {
  p = fract(p * 0.1031);
  p += dot(p, p.zyx + 31.32);
  return fract((p.x + p.y) * p.z);
}

/** Smooth value noise in [0, 1]: lattice values blended with a smoothstep. */
float grainValue(vec3 p) {
  vec3 i = floor(p);
  vec3 f = fract(p);
  vec3 u = f * f * (3.0 - 2.0 * f);
  return mix(
    mix(mix(grainHash(i), grainHash(i + vec3(1, 0, 0)), u.x),
        mix(grainHash(i + vec3(0, 1, 0)), grainHash(i + vec3(1, 1, 0)), u.x), u.y),
    mix(mix(grainHash(i + vec3(0, 0, 1)), grainHash(i + vec3(1, 0, 1)), u.x),
        mix(grainHash(i + vec3(0, 1, 1)), grainHash(i + vec3(1, 1, 1)), u.x), u.y),
    u.z);
}

/** Two octaves, so the grain has no visible lattice. */
float grainNoise(vec3 p) {
  return 0.65 * grainValue(p) + 0.35 * grainValue(p * 2.31 + 17.0);
}

/**
 * Tilts the normal n by a height field whose screen-space change is dh, using the surface's own
 * screen-space derivatives (no tangents needed): the surface-gradient form of bump mapping.
 */
vec3 grainBump(vec3 surface, vec3 n, vec2 dh, float faceDir) {
  vec3 sx = dFdx(surface);
  vec3 sy = dFdy(surface);
  vec3 r1 = cross(sy, n);
  vec3 r2 = cross(n, sx);
  float det = dot(sx, r1) * faceDir;
  vec3 gradient = sign(det) * (dh.x * r1 + dh.y * r2);
  return normalize(abs(det) * n - gradient);
}
`;

/**
 * Adds the grain to a physical material. The bump fades out where a noise cell gets smaller than
 * about two pixels, since a grain finer than the screen would only shimmer.
 */
export function addGrain(material: THREE.MeshPhysicalMaterial, scale: GrainScale, options: GrainOptions): void {
  material.onBeforeCompile = (shader) => {
    shader.uniforms.grainScale = scale;
    shader.vertexShader = shader.vertexShader
      .replace("#include <common>", "#include <common>\nvarying vec3 vGrainPos;")
      .replace("#include <begin_vertex>", "#include <begin_vertex>\nvGrainPos = position;");
    shader.fragmentShader = shader.fragmentShader.replace("#include <common>", `#include <common>\n${NOISE}`).replace(
      "#include <normal_fragment_maps>",
      /* glsl */ `#include <normal_fragment_maps>
      {
        vec3 grainP = vGrainPos * grainScale;
        float grain = grainNoise(grainP);
        float grainFade = 1.0 - smoothstep(0.3, 0.6, length(fwidth(grainP)));
        // The height is in puzzle units: bump slope times the size of one noise cell.
        float height = grain * ${options.bump.toFixed(4)} / grainScale * grainFade;
        normal = grainBump(-vViewPosition, normal, vec2(dFdx(height), dFdy(height)), faceDirection);
        roughnessFactor = clamp(roughnessFactor * (1.0 + (grain - 0.5) * ${(2 * options.roughness).toFixed(4)}), 0.0, 1.0);
      }`,
    );
  };
  material.customProgramCacheKey = () => `grain:${options.bump}:${options.roughness}`;
  material.needsUpdate = true;
}
