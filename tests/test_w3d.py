"""W3D streams (the 3D section of DWF packages) and colours kept in Color records.

Fixtures are synthetic HSF streams; expected values are computed independently.
"""

import struct

import edrawings_kit as ed
import pytest
from test_display_bundle import PLAIN, unpack
from test_scene import shell

W3D = b"I\x06\x9a\0\0;W3D V01.00\nI\0\0\0\0"


def w3d(body, version="12.15"):
    """A W3D stream: the version line ends with NUL and the prologue follows."""
    return f";; HSF V{version} ".encode() + b"\0" + W3D + body


def plain(body, version):
    return f";; HSF V{version} \n".encode() + body


def opened(name):
    return b"(" + bytes([len(name)]) + name


def material(diffuse, transmission=None):
    """A Color record for faces: diffuse and, optionally, transmission as RGB bytes."""
    channels = 1 | (8 if transmission is not None else 0)
    out = b'"\x01' + bytes([channels, 0]) + bytes(diffuse)
    if transmission is not None:
        out += b"\0" + bytes(transmission)
    return out


def named(text):
    """A Color record for faces whose diffuse channel is text."""
    return b'"\x01\x01' + bytes([len(text)]) + text


def face_lock():
    """Rendering Options locking every channel of the face colour."""
    return (
        b"R"
        + struct.pack("<6I", 0x00100000, 0x00100000, 4, 4, 1, 1)
        + b"\xff\x01\xff\x01"
    )


def colors(data, filename="model.hsf"):
    display = ed.read(data, filename=filename).read_display(**PLAIN)
    buffers = display.instance_buffers()
    return display, unpack(buffers.colors), unpack(buffers.color_sources)


BODY = (
    opened(b"a")
    + material((10, 20, 30))
    + shell()
    + b")"
    + opened(b"b")
    + material((40, 50, 60), (255, 255, 255))
    + shell()
    + b")"
    + opened(b"c")
    + material((70, 80, 90), (51, 51, 51))
    + shell()
    + b")"
    + opened(b"d")
    + shell()
    + b")\0"
)


def test_w3d_stream_is_read_as_hsf_with_material_colours():
    data = w3d(BODY)
    document = ed.read(data, filename="model.hsf")
    assert document.inspection.input_kind == "raw_hsf"
    parsed = document.parse_hsf(mode="strict")
    assert parsed.summary.header.version == "12.15"
    kinds = [r.kind for r in parsed.summary.records[:3]]
    assert kinds == ["file_info", "comment", "file_info"]

    display, rgba, sources = colors(data)
    # Diffuse gives the colour; the transmission (black is opaque) the alpha.
    assert rgba == (
        (10, 20, 30, 255),
        (40, 50, 60, 0),
        (70, 80, 90, 204),
        (0, 0, 0, 0),
    )
    assert sources == (
        ed.COLOR_SOURCE_HSF,
        ed.COLOR_SOURCE_HSF,
        ed.COLOR_SOURCE_HSF,
        ed.COLOR_SOURCE_NONE,
    )
    stats = display.summary.statistics
    assert (stats.bodies, stats.instances, stats.colors_from_hsf) == (4, 4, 3)
    assert stats.unparsed_bytes == 0
    assert display.summary.document.hsf_version == "12.15"


def test_w3d_locked_colour_overrides_the_parts_below():
    part = opened(b"part") + material((0, 0, 255)) + shell() + b")"
    data = w3d(
        opened(b"placed")
        + face_lock()
        + material((255, 0, 0), (102, 102, 102))
        + part
        + b")"
        + opened(b"free")
        + part
        + b")\0"
    )
    _, rgba, _ = colors(data)
    assert rgba == ((255, 0, 0, 153), (0, 0, 255, 255))


@pytest.mark.parametrize(
    ("version", "evaluated"),
    [
        ("8.05", True),
        ("10.02", True),
        ("13.05", True),
        ("14.50", False),
        ("19.10", False),
    ],
)
def test_color_records_give_colours_only_before_14_50(version, evaluated):
    # eDrawings streams before HSF 14.50 keep their colours in Color records,
    # as bytes or as text; later streams keep the previous colour sources.
    data = plain(
        opened(b"a")
        + material((10, 20, 30))
        + shell()
        + b")"
        + opened(b"b")
        + named(b"diffuse color=(r=1 g=0.5 b=0)")
        + shell()
        + b")\0",
        version,
    )
    _, rgba, sources = colors(data)
    if evaluated:
        assert rgba == ((10, 20, 30, 255), (255, 128, 0, 255))
        assert sources == (ed.COLOR_SOURCE_HSF, ed.COLOR_SOURCE_HSF)
    else:
        assert rgba == ((0, 0, 0, 0), (0, 0, 0, 0))
        assert sources == (ed.COLOR_SOURCE_NONE, ed.COLOR_SOURCE_NONE)


def test_w3d_textured_face_takes_the_colour_stated_next_to_its_texture():
    # A textured face is written as its colour and one quoted texture name. The
    # texture is not applied; a name alone leaves the colour above in effect.
    data = w3d(
        opened(b"part")
        + material((10, 20, 30))
        + shell()
        + opened(b"stated")
        + named(b'r=1 g=0.5 b=0 "wood"')
        + shell()
        + b")"
        + opened(b"reversed")
        + named(b'"wood" (r=0 g=0.2 b=1)')
        + shell()
        + b")"
        + opened(b"bare")
        + named(b'"wood"')
        + shell()
        + b"))\0"
    )
    _, rgba, sources = colors(data)
    assert rgba == (
        (10, 20, 30, 255),
        (255, 128, 0, 255),
        (0, 51, 255, 255),
        (10, 20, 30, 255),
    )
    assert set(sources) == {ed.COLOR_SOURCE_HSF}


def test_nul_terminated_version_line_needs_the_w3d_prologue():
    with pytest.raises(ed.EdrawingsError):
        ed.read(b";; HSF V12.15 \0" + BODY, filename="model.hsf").parse_hsf()
