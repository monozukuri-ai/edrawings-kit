"""The JSON summaries of the native module become immutable models."""

from __future__ import annotations

import json
from dataclasses import dataclass

from edrawings_kit import models
from edrawings_kit.models import ByteRange, Diagnostic, _convert, _decode


@dataclass(frozen=True)
class _Leaf(models.Model):
    value: int
    points: tuple[tuple[float, ...], ...]
    label: str | None


@dataclass(frozen=True)
class _Tree(models.Model):
    name: str
    leaf: _Leaf | None
    leaves: tuple[_Leaf, ...]
    children: tuple[_Tree, ...]
    span: ByteRange | None


def test_summaries_decode_into_nested_immutable_models() -> None:
    data = {
        "name": "root",
        "leaf": {"value": 1, "points": [[0.0, 1.5], [2.0, 3.0]], "label": None},
        "leaves": [
            {"value": 2, "points": [], "label": "a"},
            {"value": 3, "points": [[4.0]], "label": "b"},
        ],
        "children": [
            {"name": "child", "leaf": None, "leaves": [], "children": [], "span": None}
        ],
        "span": {"offset": 4, "length": 8},
    }
    tree = _decode(_Tree, json.dumps(data))
    assert tree == _Tree(
        name="root",
        leaf=_Leaf(1, ((0.0, 1.5), (2.0, 3.0)), None),
        leaves=(_Leaf(2, (), "a"), _Leaf(3, ((4.0,),), "b")),
        children=(_Tree("child", None, (), (), None),),
        span=ByteRange(4, 8),
    )
    # Lists become tuples at every depth; plain values are kept as they are.
    assert type(tree.leaves) is tuple
    assert type(tree.leaf.points) is tuple
    assert type(tree.leaf.points[0]) is tuple
    assert type(tree.children[0].leaves) is tuple
    assert tree.to_dict() == data


def test_conversion_follows_the_annotation_not_the_value() -> None:
    # An optional value stays None, whatever it would hold.
    assert _convert(_Leaf | None, None) is None
    assert _convert(tuple[_Leaf, ...] | None, None) is None
    assert _convert(tuple[float, ...], [1, 2.5]) == (1, 2.5)
    # Annotations without a model or a tuple keep the decoded JSON value.
    payload = {"a": [1, 2]}
    assert _convert(dict[str, object], payload) is payload
    assert _convert(str, "text") == "text"
    diagnostic = _convert(
        Diagnostic,
        {
            "code": "x",
            "severity": "info",
            "classification": "partial",
            "stage": "hsf",
            "entry_id": None,
            "domain_id": None,
            "byte_range": {"offset": 1, "length": 2},
            "message": "m",
            "opcode": None,
            "hsf_version": None,
            "impact": None,
        },
    )
    assert diagnostic.byte_range == ByteRange(1, 2)
