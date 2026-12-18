"""Headless Blender 2D Smooth-Outline Icon & Project Mark Generator for Zylthra v3.

Constructs all icons as pure 2D Bezier curves with smooth rounded turns and uniform
stroke outlines (no 3D shading or perspective), renders supersampled 2D PNGs via an
orthographic top-down camera with flat Emission shaders, generates multi-size PNGs,
ICO, ICNS, a QA contact sheet, and exports clean SVG path data for the Svelte UI.

Run:
    blender -b --factory-startup --python assets/blender/generate_2d_icons.py
"""

from __future__ import annotations

import json
import math
import os
import struct
import sys
from pathlib import Path

import bpy
from mathutils import Vector

REPO_ROOT = Path(__file__).resolve().parents[2]
OUT_ICONS_DIR = REPO_ROOT / "assets" / "icons"
TAURI_ICONS_DIR = REPO_ROOT / "src-tauri" / "icons"
SVELTE_ICONS_FILE = REPO_ROOT / "src" / "lib" / "icons" / "blenderIcons.ts"
SHEET_PATH = REPO_ROOT / "assets" / "blender" / "icon_sheet.png"


def clear_scene() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)


def srgb_to_linear(c: float) -> float:
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def hex_to_linear_rgba(hex_str: str, alpha: float = 1.0) -> tuple[float, float, float, float]:
    h = hex_str.lstrip("#")
    r = srgb_to_linear(int(h[0:2], 16) / 255.0)
    g = srgb_to_linear(int(h[2:4], 16) / 255.0)
    b = srgb_to_linear(int(h[4:6], 16) / 255.0)
    return (r, g, b, alpha)


def make_flat_material(name: str, hex_color: str) -> bpy.types.Material:
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    emit = nt.nodes.new("ShaderNodeEmission")
    emit.inputs["Color"].default_value = hex_to_linear_rgba(hex_color)
    emit.inputs["Strength"].default_value = 1.0
    nt.links.new(emit.outputs["Emission"], out.inputs["Surface"])
    return mat


def setup_2d_render(resolution: int, ortho_scale: float = 2.0) -> None:
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 16
    scene.cycles.use_adaptive_sampling = False
    scene.cycles.use_denoising = False
    scene.cycles.max_bounces = 0
    scene.cycles.diffuse_bounces = 0
    scene.cycles.glossy_bounces = 0
    scene.cycles.transmission_bounces = 0
    scene.cycles.transparent_max_bounces = 4
    scene.render.resolution_x = resolution
    scene.render.resolution_y = resolution
    scene.render.resolution_percentage = 100
    scene.render.film_transparent = True
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.image_settings.color_depth = "8"
    scene.view_settings.view_transform = "Standard"
    scene.view_settings.look = "None"
    scene.view_settings.exposure = 0.0
    scene.view_settings.gamma = 1.0

    # Transparent world
    world = bpy.data.worlds.new("World2D")
    scene.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    if bg:
        bg.inputs["Color"].default_value = (0.0, 0.0, 0.0, 1.0)
        bg.inputs["Strength"].default_value = 0.0

    # Pure top-down orthographic camera
    cam_data = bpy.data.cameras.new("OrthoCam2D")
    cam_data.type = "ORTHO"
    cam_data.ortho_scale = ortho_scale
    cam_data.clip_start = 0.1
    cam_data.clip_end = 50.0
    cam_obj = bpy.data.objects.new("OrthoCam2D", cam_data)
    scene.collection.objects.link(cam_obj)
    cam_obj.location = (0.0, 0.0, 10.0)
    cam_obj.rotation_euler = (0.0, 0.0, 0.0)
    scene.camera = cam_obj


def add_rounded_rect_fill(
    name: str,
    w: float,
    h: float,
    r: float,
    z: float,
    mat: bpy.types.Material,
    cx: float = 0.0,
    cy: float = 0.0,
) -> bpy.types.Object:
    """Create a filled 2D rounded rectangle with true circular-arc Bezier corners."""
    hw, hh = w / 2.0, h / 2.0
    r = min(r, hw, hh)
    k = 0.552284749831 * r  # cubic Bezier kappa for smooth 90-deg arc

    # 8 control points around perimeter (counter-clockwise)
    pts = [
        # (co, handle_left, handle_right)
        ((cx + hw - r, cy + hh), (cx + hw - r - 0.01, cy + hh), (cx + hw - r + k, cy + hh)),
        ((cx + hw, cy + hh - r), (cx + hw, cy + hh - r + k), (cx + hw, cy + hh - r - 0.01)),
        ((cx + hw, cy - hh + r), (cx + hw, cy - hh + r + 0.01), (cx + hw, cy - hh + r - k)),
        ((cx + hw - r, cy - hh), (cx + hw - r + k, cy - hh), (cx + hw - r - 0.01, cy - hh)),
        ((cx - hw + r, cy - hh), (cx - hw + r + 0.01, cy - hh), (cx - hw + r - k, cy - hh)),
        ((cx - hw, cy - hh + r), (cx - hw, cy - hh + r - k), (cx - hw, cy - hh + r + 0.01)),
        ((cx - hw, cy + hh - r), (cx - hw, cy + hh - r - 0.01), (cx - hw, cy + hh - r + k)),
        ((cx - hw + r, cy + hh), (cx - hw + r - k, cy + hh), (cx - hw + r + 0.01, cy + hh)),
    ]

    curve = bpy.data.curves.new(name=name, type="CURVE")
    curve.dimensions = "2D"
    curve.fill_mode = "BOTH"
    curve.resolution_u = 48

    spline = curve.splines.new("BEZIER")
    spline.bezier_points.add(len(pts) - 1)
    spline.use_cyclic_u = True
    for i, (co, hl, hr) in enumerate(pts):
        bp = spline.bezier_points[i]
        bp.co = (co[0], co[1], 0.0)
        bp.handle_left_type = "FREE"
        bp.handle_right_type = "FREE"
        bp.handle_left = (hl[0], hl[1], 0.0)
        bp.handle_right = (hr[0], hr[1], 0.0)

    obj = bpy.data.objects.new(name, curve)
    obj.location = (0.0, 0.0, z)
    obj.data.materials.append(mat)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def add_smooth_stroke(
    name: str,
    points: list[tuple[float, float]],
    stroke_width: float,
    z: float,
    mat: bpy.types.Material,
    closed: bool = False,
    corner_radius: float = 0.0,
) -> tuple[bpy.types.Object, list[tuple[float, float]]]:
    """Create a 2D flat uniform-width smooth-outline stroke with round caps & smooth turns."""
    # Subdivide corners smoothly into quadratic-like fillet samples if corner_radius > 0
    sampled: list[tuple[float, float]] = []
    n = len(points)

    if corner_radius > 0.0 and n >= 3:
        for i in range(n):
            if not closed and (i == 0 or i == n - 1):
                sampled.append(points[i])
                continue
            p_prev = Vector(points[(i - 1) % n])
            p_curr = Vector(points[i])
            p_next = Vector(points[(i + 1) % n])
            v1 = p_prev - p_curr
            v2 = p_next - p_curr
            l1, l2 = v1.length, v2.length
            if l1 < 1e-6 or l2 < 1e-6:
                sampled.append(points[i])
                continue
            rad = min(corner_radius, l1 * 0.45, l2 * 0.45)
            a = p_curr + v1.normalized() * rad
            b = p_curr + v2.normalized() * rad
            # Smooth quadratic Bezier fillet with 14 segments
            steps = 14
            for s in range(steps + 1):
                t = s / steps
                u = 1.0 - t
                pt = u * u * a + 2.0 * u * t * p_curr + t * t * b
                sampled.append((pt.x, pt.y))
    else:
        sampled = list(points)

    # Build a flat 2D ribbon mesh (with round joins & round caps) directly from the polyline
    # Using Blender curve bevel with Z-scale=0 gives a razor-sharp flat 2D outline with circular caps
    curve = bpy.data.curves.new(name=name, type="CURVE")
    curve.dimensions = "3D"
    curve.resolution_u = 32
    curve.bevel_depth = stroke_width / 2.0
    curve.bevel_resolution = 12
    curve.use_fill_caps = True

    spline = curve.splines.new("POLY")
    spline.points.add(len(sampled) - 1)
    spline.use_cyclic_u = closed
    for i, (x, y) in enumerate(sampled):
        spline.points[i].co = (x, y, 0.0, 1.0)

    obj = bpy.data.objects.new(name, curve)
    obj.location = (0.0, 0.0, z)
    obj.scale = (1.0, 1.0, 0.001)  # flatten into pure 2D plane
    obj.data.materials.append(mat)
    bpy.context.scene.collection.objects.link(obj)

    # Add smooth round endcaps for open strokes
    if not closed and len(sampled) >= 2:
        for idx, (ex, ey) in enumerate([sampled[0], sampled[-1]]):
            add_circle_fill(f"{name}_cap_{idx}", ex, ey, stroke_width / 2.0, z, mat)

    return obj, sampled


def add_circle_fill(
    name: str,
    cx: float,
    cy: float,
    radius: float,
    z: float,
    mat: bpy.types.Material,
) -> bpy.types.Object:
    k = 0.552284749831 * radius
    pts = [
        ((cx, cy + radius), (cx - k, cy + radius), (cx + k, cy + radius)),
        ((cx + radius, cy), (cx + radius, cy + k), (cx + radius, cy - k)),
        ((cx, cy - radius), (cx + k, cy - radius), (cx - k, cy - radius)),
        ((cx - radius, cy), (cx - radius, cy - k), (cx - radius, cy + k)),
    ]
    curve = bpy.data.curves.new(name=name, type="CURVE")
    curve.dimensions = "2D"
    curve.fill_mode = "BOTH"
    curve.resolution_u = 36
    spline = curve.splines.new("BEZIER")
    spline.bezier_points.add(3)
    spline.use_cyclic_u = True
    for i, (co, hl, hr) in enumerate(pts):
        bp = spline.bezier_points[i]
        bp.co = (co[0], co[1], 0.0)
        bp.handle_left_type = "FREE"
        bp.handle_right_type = "FREE"
        bp.handle_left = (hl[0], hl[1], 0.0)
        bp.handle_right = (hr[0], hr[1], 0.0)
    obj = bpy.data.objects.new(name, curve)
    obj.location = (0.0, 0.0, z)
    obj.data.materials.append(mat)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def add_circle_outline(
    name: str,
    cx: float,
    cy: float,
    radius: float,
    stroke_width: float,
    z: float,
    mat: bpy.types.Material,
    segs: int = 64,
) -> bpy.types.Object:
    pts = [
        (cx + radius * math.cos(2 * math.pi * i / segs), cy + radius * math.sin(2 * math.pi * i / segs))
        for i in range(segs)
    ]
    obj, _ = add_smooth_stroke(name, pts, stroke_width, z, mat, closed=True)
    return obj


def render_project_icon() -> None:
    """Render the Zylthra v3 2D smooth-outline project icon at 1024x1024."""
    clear_scene()
    setup_2d_render(resolution=1024, ortho_scale=2.0)

    mat_bg = make_flat_material("PlateBg", "#12161E")
    mat_border = make_flat_material("PlateOutline", "#3B82F6")
    mat_inner = make_flat_material("InnerTrack", "#232B3A")
    mat_glyph = make_flat_material("ZGlyph", "#EDF2FA")
    mat_accent = make_flat_material("AccentStream", "#60A5FA")
    mat_dot = make_flat_material("NodeDot", "#34D399")

    # Outer smooth squircle frame (2D outline ring + deep slate plate)
    add_rounded_rect_fill("OuterOutline", 1.82, 1.82, 0.44, 0.00, mat_border)
    add_rounded_rect_fill("InnerPlate", 1.68, 1.68, 0.38, 0.05, mat_bg)
    add_rounded_rect_fill("InnerHairline", 1.50, 1.50, 0.31, 0.08, mat_inner)
    add_rounded_rect_fill("InnerCore", 1.46, 1.46, 0.29, 0.10, mat_bg)

    # Primary smooth-turn continuous 2D 'Z' outline ribbon
    z_main = [
        (-0.46, 0.40),
        (0.42, 0.40),
        (-0.42, -0.40),
        (0.46, -0.40),
    ]
    add_smooth_stroke("ZMainOutline", z_main, stroke_width=0.145, z=0.20, mat=mat_glyph, corner_radius=0.19)

    # Secondary parallel data-stream contour (smooth offset turn echoing synthetic synthesis)
    z_echo_top = [
        (-0.44, 0.17),
        (-0.08, 0.17),
    ]
    add_smooth_stroke("ZEchoTop", z_echo_top, stroke_width=0.075, z=0.22, mat=mat_accent, corner_radius=0.05)

    z_echo_bot = [
        (0.08, -0.17),
        (0.44, -0.17),
    ]
    add_smooth_stroke("ZEchoBot", z_echo_bot, stroke_width=0.075, z=0.22, mat=mat_accent, corner_radius=0.05)

    # Precision synthesis node dots (smooth circular accents at stream terminals)
    add_circle_fill("NodeTopRight", 0.44, 0.17, 0.068, 0.24, mat_dot)
    add_circle_fill("NodeBotLeft", -0.44, -0.17, 0.068, 0.24, mat_accent)

    OUT_ICONS_DIR.mkdir(parents=True, exist_ok=True)
    TAURI_ICONS_DIR.mkdir(parents=True, exist_ok=True)

    master_png = OUT_ICONS_DIR / "zylthra-1024.png"
    bpy.context.scene.render.filepath = str(master_png)
    bpy.ops.render.render(write_still=True)

    # Downsample cleanly with PIL to all Tauri & repo icon sizes + ICO + ICNS
    from PIL import Image

    img = Image.open(master_png).convert("RGBA")
    sizes = [16, 24, 32, 48, 64, 96, 128, 192, 256, 512]
    for sz in sizes:
        resized = img.resize((sz, sz), Image.Resampling.LANCZOS)
        resized.save(OUT_ICONS_DIR / f"zylthra-{sz}.png")
    img.resize((512, 512), Image.Resampling.LANCZOS).save(OUT_ICONS_DIR / "zylthra.png")

    # Tauri v2 required icons
    img.resize((32, 32), Image.Resampling.LANCZOS).save(TAURI_ICONS_DIR / "32x32.png")
    img.resize((128, 128), Image.Resampling.LANCZOS).save(TAURI_ICONS_DIR / "128x128.png")
    img.resize((256, 256), Image.Resampling.LANCZOS).save(TAURI_ICONS_DIR / "128x128@2x.png")
    img.resize((512, 512), Image.Resampling.LANCZOS).save(TAURI_ICONS_DIR / "icon.png")

    # Multi-size Windows ICO
    ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    img.save(OUT_ICONS_DIR / "zylthra.ico", format="ICO", sizes=ico_sizes)
    img.save(TAURI_ICONS_DIR / "icon.ico", format="ICO", sizes=ico_sizes)

    # macOS ICNS (PNG-backed ic07/ic08/ic09/ic10 chunks)
    def write_icns(dest: Path) -> None:
        chunks = []
        for code, sz in [(b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024)]:
            from io import BytesIO
            buf = BytesIO()
            img.resize((sz, sz), Image.Resampling.LANCZOS).save(buf, format="PNG")
            data = buf.getvalue()
            chunks.append(code + struct.pack(">I", len(data) + 8) + data)
        body = b"".join(chunks)
        dest.write_bytes(b"icns" + struct.pack(">I", len(body) + 8) + body)

    write_icns(OUT_ICONS_DIR / "zylthra.icns")
    write_icns(TAURI_ICONS_DIR / "icon.icns")


# ---------------------------------------------------------------------------
# In-App 2D Smooth-Outline Icon Library (Blender-authored -> SVG + QA Sheet)
# All coordinates are in normalized 24x24 viewBox space (converted to Blender space)
# ---------------------------------------------------------------------------

def _fillet_svg_path(pts: list[tuple[float, float]], r: float = 2.0, closed: bool = False) -> str:
    """Convert polyline into smooth SVG path with rounded quadratic Bezier turns."""
    n = len(pts)
    if n < 2:
        return ""
    if n == 2 or r <= 0.0:
        cmds = [f"M {pts[0][0]:.2f} {pts[0][1]:.2f}"]
        for x, y in pts[1:]:
            cmds.append(f"L {x:.2f} {y:.2f}")
        if closed:
            cmds.append("Z")
        return " ".join(cmds)

    cmds: list[str] = []
    for i in range(n):
        if not closed and i == 0:
            cmds.append(f"M {pts[0][0]:.2f} {pts[0][1]:.2f}")
            continue
        if not closed and i == n - 1:
            cmds.append(f"L {pts[-1][0]:.2f} {pts[-1][1]:.2f}")
            continue
        p_prev = Vector(pts[(i - 1) % n])
        p_curr = Vector(pts[i])
        p_next = Vector(pts[(i + 1) % n])
        v1 = p_prev - p_curr
        v2 = p_next - p_curr
        l1, l2 = v1.length, v2.length
        rad = min(r, l1 * 0.45, l2 * 0.45)
        a = p_curr + v1.normalized() * rad
        b = p_curr + v2.normalized() * rad
        if i == 0 and closed:
            cmds.append(f"M {a.x:.2f} {a.y:.2f}")
        else:
            cmds.append(f"L {a.x:.2f} {a.y:.2f}")
        cmds.append(f"Q {p_curr.x:.2f} {p_curr.y:.2f} {b.x:.2f} {b.y:.2f}")
    if closed:
        cmds.append("Z")
    return " ".join(cmds)


# Each icon is defined by smooth 2D strokes: (points_24x24, corner_radius, closed) and optional circles (cx, cy, r)
IN_APP_ICONS: dict[str, dict] = {
    "brand": {
        "strokes": [
            ([(3.5, 3.5), (20.5, 3.5), (20.5, 20.5), (3.5, 20.5)], 4.8, True),
            ([(7.6, 7.4), (16.4, 7.4), (7.6, 16.6), (16.4, 16.6)], 2.2, False),
        ],
        "circles": [(16.6, 12.0, 0.95), (7.4, 12.0, 0.95)],
    },
    "schema": {
        "strokes": [
            ([(3.5, 4.5), (20.5, 4.5), (20.5, 19.5), (3.5, 19.5)], 2.8, True),
            ([(3.5, 9.5), (20.5, 9.5)], 0.0, False),
            ([(9.5, 9.5), (9.5, 19.5)], 0.0, False),
            ([(13.0, 14.5), (17.2, 14.5)], 0.0, False),
        ],
        "circles": [],
    },
    "grid": {
        "strokes": [
            ([(3.5, 4.0), (20.5, 4.0), (20.5, 20.0), (3.5, 20.0)], 2.8, True),
            ([(3.5, 9.3), (20.5, 9.3)], 0.0, False),
            ([(3.5, 14.7), (20.5, 14.7)], 0.0, False),
            ([(10.0, 4.0), (10.0, 20.0)], 0.0, False),
        ],
        "circles": [],
    },
    "console": {
        "strokes": [
            ([(3.5, 4.5), (20.5, 4.5), (20.5, 19.5), (3.5, 19.5)], 2.8, True),
            ([(7.5, 9.5), (10.8, 12.0), (7.5, 14.5)], 0.9, False),
            ([(12.5, 14.5), (16.5, 14.5)], 0.0, False),
        ],
        "circles": [],
    },
    "providers": {
        "strokes": [
            ([(3.8, 4.2), (20.2, 4.2), (20.2, 10.2), (3.8, 10.2)], 2.4, True),
            ([(3.8, 13.8), (20.2, 13.8), (20.2, 19.8), (3.8, 19.8)], 2.4, True),
            ([(13.8, 7.2), (17.0, 7.2)], 0.0, False),
            ([(13.8, 16.8), (17.0, 16.8)], 0.0, False),
        ],
        "circles": [(7.2, 7.2, 0.85), (7.2, 16.8, 0.85)],
    },
    "library": {
        "strokes": [
            ([(4.0, 5.5), (10.0, 5.5), (11.8, 7.8), (20.0, 7.8), (20.0, 18.5), (4.0, 18.5)], 2.2, True),
            ([(8.0, 13.2), (16.0, 13.2)], 0.0, False),
        ],
        "circles": [],
    },
    "play": {
        "strokes": [
            ([(7.2, 5.2), (18.8, 12.0), (7.2, 18.8)], 2.0, True),
        ],
        "circles": [],
    },
    "preview": {
        "strokes": [
            ([(3.2, 12.0), (7.2, 7.0), (16.8, 7.0), (20.8, 12.0), (16.8, 17.0), (7.2, 17.0)], 3.8, True),
        ],
        "circles": [(12.0, 12.0, 2.6)],
    },
    "export": {
        "strokes": [
            ([(4.5, 14.0), (4.5, 19.0), (19.5, 19.0), (19.5, 14.0)], 2.4, False),
            ([(12.0, 14.5), (12.0, 5.0)], 0.0, False),
            ([(8.2, 8.8), (12.0, 5.0), (15.8, 8.8)], 1.0, False),
        ],
        "circles": [],
    },
    "offline": {
        "strokes": [
            ([(12.0, 3.8), (19.0, 6.8), (19.0, 12.5), (12.0, 20.0), (5.0, 12.5), (5.0, 6.8)], 2.6, True),
            ([(9.0, 12.2), (11.2, 14.4), (15.4, 9.8)], 0.8, False),
        ],
        "circles": [],
    },
    "plus": {
        "strokes": [
            ([(12.0, 5.5), (12.0, 18.5)], 0.0, False),
            ([(5.5, 12.0), (18.5, 12.0)], 0.0, False),
        ],
        "circles": [],
    },
    "trash": {
        "strokes": [
            ([(5.0, 7.0), (19.0, 7.0)], 0.0, False),
            ([(9.2, 7.0), (9.2, 4.5), (14.8, 4.5), (14.8, 7.0)], 1.1, False),
            ([(6.8, 7.0), (7.4, 19.2), (16.6, 19.2), (17.2, 7.0)], 2.0, False),
            ([(10.3, 10.5), (10.3, 15.8)], 0.0, False),
            ([(13.7, 10.5), (13.7, 15.8)], 0.0, False),
        ],
        "circles": [],
    },
    "copy": {
        "strokes": [
            ([(8.5, 8.5), (19.5, 8.5), (19.5, 19.5), (8.5, 19.5)], 2.2, True),
            ([(15.5, 8.5), (15.5, 4.5), (4.5, 4.5), (4.5, 15.5), (8.5, 15.5)], 2.2, False),
        ],
        "circles": [],
    },
    "pause": {
        "strokes": [
            ([(7.2, 5.5), (10.2, 5.5), (10.2, 18.5), (7.2, 18.5)], 1.2, True),
            ([(13.8, 5.5), (16.8, 5.5), (16.8, 18.5), (13.8, 18.5)], 1.2, True),
        ],
        "circles": [],
    },
    "stop": {
        "strokes": [
            ([(6.0, 6.0), (18.0, 6.0), (18.0, 18.0), (6.0, 18.0)], 2.6, True),
        ],
        "circles": [],
    },
    "theme": {
        "strokes": [
            ([(12.0, 3.8), (12.0, 20.2)], 0.0, False),
        ],
        "circles": [(12.0, 12.0, 8.2)],
    },
    "check": {
        "strokes": [
            ([(5.2, 12.6), (9.8, 17.2), (18.8, 7.2)], 1.2, False),
        ],
        "circles": [],
    },
    "spark": {
        "strokes": [
            ([(12.0, 3.8), (14.2, 9.8), (20.2, 12.0), (14.2, 14.2), (12.0, 20.2), (9.8, 14.2), (3.8, 12.0), (9.8, 9.8)], 1.4, True),
        ],
        "circles": [],
    },
    "quality": {
        "strokes": [
            ([(4.0, 18.2), (20.0, 18.2)], 0.0, False),
            ([(7.2, 18.2), (7.2, 12.2)], 0.0, False),
            ([(12.0, 18.2), (12.0, 5.8)], 0.0, False),
            ([(16.8, 18.2), (16.8, 9.4)], 0.0, False),
        ],
        "circles": [],
    },
    "import": {
        "strokes": [
            ([(4.5, 14.0), (4.5, 19.0), (19.5, 19.0), (19.5, 14.0)], 2.4, False),
            ([(12.0, 5.0), (12.0, 14.5)], 0.0, False),
            ([(8.2, 10.7), (12.0, 14.5), (15.8, 10.7)], 1.0, False),
        ],
        "circles": [],
    },
}


def render_icon_sheet_and_export_ts() -> None:
    """Render a 5x4 Blender 2D contact sheet of all in-app icons and emit blenderIcons.ts."""
    clear_scene()
    cols, rows = 5, 4
    cell = 1.6
    width = cols * cell
    height = rows * cell
    setup_2d_render(resolution=1000, ortho_scale=max(width, height) + 0.6)
    bpy.context.scene.render.resolution_x = 1200
    bpy.context.scene.render.resolution_y = 960

    mat_canvas = make_flat_material("SheetBg", "#0E1117")
    mat_tile = make_flat_material("TileBg", "#161B24")
    mat_tile_border = make_flat_material("TileBorder", "#262E3D")
    mat_stroke = make_flat_material("IconStroke", "#E6ECF5")
    mat_brand_accent = make_flat_material("BrandAccent", "#60A5FA")

    add_rounded_rect_fill("CanvasBg", width + 2.0, height + 2.0, 0.0, -0.2, mat_canvas)

    names = list(IN_APP_ICONS.keys())
    ts_entries: dict[str, dict] = {}

    for idx, name in enumerate(names):
        r_idx = idx // cols
        c_idx = idx % cols
        ox = (c_idx - (cols - 1) / 2.0) * cell
        oy = ((rows - 1) / 2.0 - r_idx) * cell

        add_rounded_rect_fill(f"TileB_{name}", 1.32, 1.32, 0.22, -0.05, mat_tile_border, ox, oy)
        add_rounded_rect_fill(f"Tile_{name}", 1.26, 1.26, 0.20, 0.0, mat_tile, ox, oy)

        spec = IN_APP_ICONS[name]
        svg_paths: list[str] = []
        svg_circles: list[dict] = []

        # Map 24x24 SVG coords (Y down) -> Blender local tile coords (Y up)
        scale = 0.88 / 24.0
        stroke_w = 1.75 * scale

        for s_i, (pts, crad, closed) in enumerate(spec["strokes"]):
            svg_paths.append(_fillet_svg_path(pts, r=crad, closed=closed))
            b_pts = [(ox + (x - 12.0) * scale, oy + (12.0 - y) * scale) for x, y in pts]
            mat_use = mat_brand_accent if (name == "brand" and s_i >= 2) else mat_stroke
            add_smooth_stroke(
                f"Ic_{name}_{s_i}",
                b_pts,
                stroke_width=stroke_w,
                z=0.10 + s_i * 0.01,
                mat=mat_use,
                closed=closed,
                corner_radius=crad * scale,
            )

        for c_i, (cx, cy, cr) in enumerate(spec["circles"]):
            svg_circles.append({"cx": cx, "cy": cy, "r": cr})
            bx = ox + (cx - 12.0) * scale
            by = oy + (12.0 - cy) * scale
            if cr <= 1.2:
                add_circle_fill(f"IcC_{name}_{c_i}", bx, by, cr * scale, 0.15, mat_stroke)
            else:
                add_circle_outline(f"IcC_{name}_{c_i}", bx, by, cr * scale, stroke_w, 0.15, mat_stroke)

        ts_entries[name] = {"paths": svg_paths, "circles": svg_circles}

    SHEET_PATH.parent.mkdir(parents=True, exist_ok=True)
    bpy.context.scene.render.filepath = str(SHEET_PATH)
    bpy.ops.render.render(write_still=True)

    # Emit TypeScript icon module directly from Blender's smooth Bezier geometry
    SVELTE_ICONS_FILE.parent.mkdir(parents=True, exist_ok=True)
    ts_code = (
        "// Auto-generated by assets/blender/generate_2d_icons.py (Blender headless 2D smooth-outline curves)\n"
        "export interface IconCircle { cx: number; cy: number; r: number }\n"
        "export interface BlenderIconSpec { paths: readonly string[]; circles: readonly IconCircle[] }\n\n"
        f"export const BLENDER_ICONS = {json.dumps(ts_entries, indent=2)} as const satisfies Record<string, BlenderIconSpec>;\n\n"
        "export type IconName = keyof typeof BLENDER_ICONS;\n"
    )
    SVELTE_ICONS_FILE.write_text(ts_code, encoding="utf-8")


if __name__ == "__main__":
    render_project_icon()
    render_icon_sheet_and_export_ts()
    print("Generated Zylthra v3 2D smooth-outline icons and contact sheet successfully.")
