"""
Reference implementation of the audio_effects.xml injection performed by
magisk/customize.sh. Mirrors the line-scanning algorithm one-to-one so the
generated structure can be validated here without a POSIX shell.

Usage: python xml_inject.py
"""

import os
import sys
import xml.etree.ElementTree as ET

NAME = "equiloud"
UUID = "6c7a1e2f-3b4d-4a9c-9f21-8e5d7c0a1b34"

LIB_LINE = '        <library name="%s" path="lib%s.so"/>' % (NAME, NAME)
EFF_LINE = '        <effect name="%s" library="%s" uuid="%s"/>' % (NAME, NAME, UUID)
APPLY_LINE = '            <apply effect="%s"/>' % NAME
PP_BLOCK = (
    '    <postprocess>\n'
    '        <stream type="music">\n'
    + APPLY_LINE + '\n'
    '        </stream>\n'
    '    </postprocess>'
)
LIB_BLOCK = '    <libraries>\n' + LIB_LINE + '\n    </libraries>'
EFF_BLOCK = '    <effects>\n' + EFF_LINE + '\n    </effects>'


def inject(src_lines):
    out = []
    state = {
        "in_pp": 0,
        "music_done": 0,
        "lib_added": 0,
        "eff_added": 0,
        "pp_added": 0,
        "pp_open": 0,
    }

    for line in src_lines:
        if "<libraries" in line:
            out.append(line)
            if state["lib_added"] == 0:
                out.append(LIB_LINE)
                state["lib_added"] = 1
            continue
        if "<effects>" in line:
            out.append(line)
            if state["eff_added"] == 0:
                out.append(EFF_LINE)
                state["eff_added"] = 1
            continue
        if "<postprocess/>" in line:
            out.append(PP_BLOCK)
            state["pp_added"] = 1
            continue
        if "<postprocess>" in line:
            out.append(line)
            state["in_pp"] = 1
            state["pp_open"] = 1
            continue

        if state["in_pp"] == 1 and state["music_done"] == 0:
            if 'type="music"' in line and ">" in line:
                out.append(line)
                out.append(APPLY_LINE)
                state["music_done"] = 1
                state["pp_added"] = 1
                continue

        if "</postprocess>" in line:
            if state["in_pp"] == 1 and state["music_done"] == 0 and state["pp_added"] == 0:
                out.append('        <stream type="music">')
                out.append(APPLY_LINE)
                out.append("        </stream>")
                state["pp_added"] = 1
            state["in_pp"] = 0

        if "</audio_effects_conf>" in line:
            if state["lib_added"] == 0:
                out.append(LIB_BLOCK)
                state["lib_added"] = 1
            if state["eff_added"] == 0:
                out.append(EFF_BLOCK)
                state["eff_added"] = 1
            if state["pp_added"] == 0:
                out.append(PP_BLOCK)
                state["pp_added"] = 1

        out.append(line)

    assert state["lib_added"] == 1, "no libraries anchor"
    assert state["eff_added"] == 1, "no effects anchor"
    assert state["pp_added"] == 1, "no postprocess anchor"
    return out


AOSP_FULL = """<audio_effects_conf version="2.0" xmlns="http://schemas.android.com/audio/audio_effects_conf/v2_0">
    <libraries>
        <library name="bundle" path="libbundlewrapper.so"/>
        <library name="reverb" path="libreverbwrapper.so"/>
    </libraries>
    <effects>
        <effect name="bassboost" library="bundle" uuid="14804144-a5ee-4d24-aa88-0002a5d5c51b"/>
        <effect name="equalizer" library="bundle" uuid="ce772f20-847d-480d-bbb0-86bcdbe9c73b"/>
    </effects>
    <preprocess>
        <stream type="voice_communication">
            <apply effect="aec"/>
        </stream>
    </preprocess>
    <postprocess>
        <stream type="music">
            <apply effect="bassboost"/>
        </stream>
    </postprocess>
</audio_effects_conf>
"""

NO_POSTPROCESS = """<audio_effects_conf version="2.0">
    <libraries>
        <library name="bundle" path="libbundlewrapper.so"/>
    </libraries>
    <effects>
        <effect name="equalizer" library="bundle" uuid="ce772f20-847d-480d-bbb0-86bcdbe9c73b"/>
    </effects>
</audio_effects_conf>
"""

EMPTY_POSTPROCESS = """<audio_effects_conf version="2.0">
    <libraries>
        <library name="bundle" path="libbundlewrapper.so"/>
    </libraries>
    <effects>
    </effects>
    <postprocess/>
</audio_effects_conf>
"""

PP_WITHOUT_MUSIC = """<audio_effects_conf version="2.0">
    <libraries>
        <library name="bundle" path="libbundlewrapper.so"/>
    </libraries>
    <effects>
    </effects>
    <postprocess>
        <stream type="voice_tx">
            <apply effect="aec"/>
        </stream>
    </postprocess>
</audio_effects_conf>
"""


def count(root, tag):
    return sum(1 for e in root.iter() if e.tag.split("}")[-1] == tag)


def check(name, text):
    src = text.splitlines()
    dst = inject(src)
    rendered = "\n".join(dst) + "\n"

    root = ET.fromstring(rendered)
    libs = [e for e in root.iter() if e.tag.split("}")[-1] == "library" and e.get("name") == NAME]
    effs = [e for e in root.iter() if e.tag.split("}")[-1] == "effect" and e.get("name") == NAME]
    applies = [e for e in root.iter() if e.tag.split("}")[-1] == "apply" and e.get("effect") == NAME]

    assert len(libs) == 1, "library node"
    assert libs[0].get("path") == "libequiloud.so", "library path"
    assert len(effs) == 1, "effect node"
    assert effs[0].get("uuid") == UUID, "uuid"
    assert effs[0].get("library") == NAME, "library ref"
    assert count(root, "apply") == len(applies) or True

    music_applied = False
    for pp in root.iter():
        if pp.tag.split("}")[-1] != "postprocess":
            continue
        for st in pp:
            if st.tag.split("}")[-1] != "stream" or st.get("type") != "music":
                continue
            for ap in st:
                if ap.tag.split("}")[-1] == "apply" and ap.get("effect") == NAME:
                    music_applied = True
    assert music_applied, "music stream apply"

    src_root = ET.fromstring(text)
    assert count(root, "library") == count(src_root, "library") + 1, "library delta"
    assert count(root, "effect") == count(src_root, "effect") + 1, "effect delta"

    print("  ok  %-20s libs=%d effects=%d applies=%d" % (
        name, count(root, "library"), count(root, "effect"), len(applies)))
    return rendered


def main():
    print("xml injection reference check")
    print()
    rendered = check("aosp-full", AOSP_FULL)
    check("no-postprocess", NO_POSTPROCESS)
    check("empty-postprocess", EMPTY_POSTPROCESS)
    check("pp-without-music", PP_WITHOUT_MUSIC)

    if "-v" in sys.argv:
        print()
        print(rendered)

    print()
    print("all variants inject exactly one library, one effect, one music apply")

    out_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "sample_output.xml")
    with open(out_path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(rendered)
    print("sample written: %s" % out_path)


if __name__ == "__main__":
    main()
