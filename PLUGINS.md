# Plugins

A plugin is a folder with a `plugin.json`. Install one with **Plugins > Install from folder**, or copy it into the plugin folder shown in that menu.
Scripts use [Rhai](https://rhai.rs). They cannot reach files, the network or other programs, and are stopped if they run too long.

```json
{
  "name": "My pack", "author": "You", "license": "CC0-1.0",
  "items": [
    { "kind": "vector", "category": "Signs", "name": "Arrow", "file": "arrow.svg" },
    { "kind": "heightmap", "category": "Animals", "name": "Bear", "file": "bear.png" },
    { "kind": "vector", "category": "Signs", "name": "Ring", "script": "ring.rhai",
      "params": [{ "name": "hole", "label": "Hole", "default": 0.5, "min": 0.1, "max": 0.9 }],
      "presets": { "Thin ring": [0.9], "Thick ring": [0.4] } }
  ]
}
```
Files can be SVG or DXF (`vector`) and PNG, JPG or STL (`heightmap`). Add `"whole": true` to a parameter for whole numbers.
Only add artwork you made or have a licence to use.

| Kind | Function to write | Returns |
|---|---|---|
| `vector` | `fn draw(a)` | a pen; it is scaled to fit |
| `heightmap` | `fn height(x, y, a)` with x and y from -1 to 1 | a height; `aspect` in the item sets width / height |
| `gadget` | `fn run(a, selection, job)` in millimetres | a pen with the new vectors |

`a` holds the parameters, such as `a.hole`. `job` has `width`, `height` and `thickness`.

```rhai
fn draw(a) { let p = pen(); p.circle(0.0, 0.0, 1.0); p.circle(0.0, 0.0, a.hole); p }
```
- **Pen:** `move_to line_to quad_to curve_to close circle(x,y,r) rect(x,y,w,h) smooth(points, closed) add(pen)`
- **New pen from a pen:** `moved(x,y) rotated(degrees) scaled(x,y) union subtract intersect offset(distance)`
- **Maths:** `noise(x,y) mix clamp smoothstep fmod atan2` and Rhai's own functions

The bundled packs in `plugins/` are full examples.
