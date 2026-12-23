// A window is a drop that fell out of the island: it lands on its top edge and pours open.
// Closing, it runs back together and is pulled up. The island draws the drop itself.
// Needs linear events: windows_in 560 ms, windows_out 220 ms.
const float kFall = 0.15; // the drop is still in the air

float box(vec2 p, vec2 middle, vec2 half_size, float r) {
  r = min(r, min(half_size.x, half_size.y));
  vec2 q = abs(p - middle) - half_size + r;
  return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
vec4 animation(vec2 uv) {
  vec2 p = uv * umbriel_size;
  float wide; float tall; float scale = 1.0;
  if (umbriel_direction > 0.0) {
    if (umbriel_linear_progress >= 1.0) return umbriel_sample(uv);
    float t = umbriel_linear_progress * 0.56 - kFall;
    if (t <= 0.0) return vec4(0.0);
    float w = 24.0; // it spreads sideways first, then runs down
    wide = 1.0 - exp(-w * 1.25 * t) * (1.0 + w * 1.25 * t);
    tall = 1.0 - exp(-w * t) * (1.0 + w * t);
    float b = max(t - 0.09, 0.0); // full: the same little bounce as every window
    scale = 1.0 - 0.02 * exp(-8.0 * b) * sin(19.0 * b) * (1.0 - smoothstep(0.32, 0.41, t));
  } else {
    float t = clamp(umbriel_linear_progress, 0.0, 1.0);
    if (t >= 1.0) return vec4(0.0);
    wide = 1.0 - t * t * t;
    tall = 1.0 - t * t * (3.0 - 2.0 * t);
  }
  vec2 size = vec2(mix(18.0, umbriel_size.x, wide), mix(8.0, umbriel_size.y, tall));
  float full = step(0.997, min(wide, tall));
  float d = box(p, vec2(umbriel_size.x * 0.5, size.y * 0.5), size * 0.5, mix(26.0, 6.0, wide * tall));
  float inside = max(full, 1.0 - smoothstep(-0.5, 0.5, d * umbriel_scale));
  vec4 window = umbriel_sample((uv - vec2(0.5, 0.0)) / scale + vec2(0.5, 0.0));
  float ink = smoothstep(0.15, 0.75, wide * tall); // black like the island, until it has room to show itself
  return mix(vec4(0.0, 0.0, 0.0, 1.0), window, ink) * inside;
}
