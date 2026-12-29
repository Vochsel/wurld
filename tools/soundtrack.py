# /// script
# requires-python = ">=3.11,<3.15"
# dependencies = ["numpy>=2.2,<3", "scipy>=1.14,<2", "soundfile>=0.13,<0.15"]
# ///
"""Score the fixed-step tour with location effects. Source time is in seconds,
picture time in integer frames. The picture is never resampled by the mixer.
"""

import argparse
import json
import math
import re
import subprocess
from functools import cache
from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.ndimage import maximum_filter1d, uniform_filter1d
from scipy.signal import butter, resample_poly, sosfilt

BANK = Path(__file__).resolve().parents[1] / "sound"
LOOPS = json.loads((BANK / "loops.json").read_text())
REPAIRS = json.loads((BANK / "repairs.json").read_text())
DRIVE = json.loads((BANK / "drive.json").read_text())
HZ = 48000
STROKE = 3.25


@cache
def read(name):
    if name == "landing":
        # Stretch the low body of a single recorded impact. Its highest
        # partials will be absorbed by grass and damp ground.
        start = round(5.968 * HZ)
        take = read("golf")[start : start + round(0.146 * HZ)]
        return resample_poly(take, 2, 1, axis=0).astype(np.float32)
    source, rate = sf.read(BANK / (name + ".flac"), dtype="float32", always_2d=True)
    if rate != HZ or source.shape[1] != 2:
        raise ValueError(f"Expected stereo 48 kHz in {name}")
    # Roll off air and handling rumble. Centre the bass in the wind and
    # footfall recordings so that the mono fold-down retains weight.
    # Crossfade out dry ticks in quiet foliage with 80 ms from the same bed.
    for t in REPAIRS.get(name, ()):
        a = round(t * HZ) - round(0.04 * HZ)
        n = round(0.08 * HZ)
        # The final marker can sit in the last 40 ms of a bed.
        f = np.sin(np.linspace(0, np.pi, n)) ** 2
        n = min(n, len(source) - a)
        f = f[:n]
        source[a : a + n] += (source[a - HZ : a + n - HZ] - source[a : a + n]) * f[
            :, None
        ]
    cutoff = LOOPS[name][3] if name in LOOPS else 52 if name == "golf" else 96
    # The air and grove carry the low end through holes two to six.
    # Keep the dove's 170 Hz coo in the distance without ducking the
    # insects or the air around it.
    if name == "clearing":
        highpass = butter(4, 598, btype="highpass", fs=HZ, output="sos")
    else:
        highpass = butter(2, cutoff, btype="highpass", fs=HZ, output="sos")
    source = sosfilt(highpass, source, axis=0).astype(np.float32)
    if name == "plop":
        # A small rounded splash. The 336 ms contact moves to 448 ms.
        source = resample_poly(source, 4, 3, axis=0)
        source = sosfilt(butter(2, 5150, fs=HZ, output="sos"), source, axis=0).astype(
            np.float32
        )
    if name in ("fronds", "sward"):
        # Keep close leaf rustle without the very sharp individual clicks
        # triggering the broadband limiter.
        bound = 0.028 if name == "fronds" else 0.011
        source = bound * np.tanh(source / bound)
    if name in ("evening", "air", "grove", "clearing"):
        corner = 5150 if name == "clearing" else 3600
        shelf = sosfilt(butter(2, corner, fs=HZ, output="sos"), source, axis=0).astype(
            np.float32
        )
        source = 0.26 * source + 0.74 * shelf
    if name in ("walk", "air", "creek"):
        mid = (source[:, 0] + source[:, 1]) * 0.5
        side = (source[:, 0] - source[:, 1]) * 0.5
        side = sosfilt(butter(2, 173, btype="highpass", fs=HZ, output="sos"), side)
        width = {"walk": 0.53, "air": 0.65, "creek": 0.834}[name]
        source[:, 0] = mid + width * side
        source[:, 1] = mid - width * side
    return source


def amp(db):
    return 10 ** (db / 20)


@cache
def loop(name):
    """Use the same equal-power joins as the interactive listener."""
    begin, end, cross, _, gain = LOOPS[name]
    raw = read(name)[round(begin * HZ) : round(end * HZ)]
    n = round(cross * HZ)
    angle = np.linspace(0, np.pi / 2, n, dtype=np.float32)[:, None]
    out = raw[n:].copy()
    out[-n:] = raw[-n:] * np.cos(angle) + raw[:n] * np.sin(angle)
    return out * amp(gain)


# Source positions in the continuous clearing recording. Leave space
# on both ends for the picture overlaps. An isolated take can use the
# same birds as its place in the full edit.
CLEARING = {
    "creek": 0.6,
    "third": 18.3,
    "ripple": 30.0,
    "fourth": 34.27,
    "grass": 50.97,
    "fifth": 54.43,
    "walk": 66.03,
    "sixth": 70.86,
}


def clearing_birds(indices):
    """One uninterrupted pass from the reeds to the summer insects."""
    source = read("clearing")
    # Leave the dove across the fairway and the bell call in the
    # distance. Keep the quieter changes of air between them.
    times, gains = zip(
        (0, -72),
        (0.36, 38.7),
        (18, 38.7),
        (20.7, 35.3),
        (25, 35.6),
        (34, 38.4),
        (39, 37.1),
        (46, 39.2),
        (53.9, 40),
        (55.0, 38.8),
        (58.7, 38.8),
        (61.2, 41),
        (65.3, 41),
        (67.6, 38.7),
        (83.9, 38.7),
        (84.7, 32),
        (86.12, 32),
        (87.07, 37.7),
        (89.48, 37.7),
        (90, -72),
    )
    gain = amp(np.interp(indices, np.array(times) * HZ, gains).astype(np.float32))
    return source[np.clip(indices, 0, len(source) - 1)] * gain[:, None]


def follow_listener(audio, take, clearing_origin=None):
    """Use the time, water, wind and shelter seen on a custom path."""
    path = take["field"]
    rate = take["rate"]
    start = round(take["start"] * HZ / rate)
    end = round((take["start"] + take["frames"]) * HZ / rate)
    # Keep the two listeners in phase through the picture dissolve.
    # A very short taper either side also smooths a straight cut.
    incoming = round(take.get("blendIn", 0) * HZ / rate)
    outgoing = round(take.get("blendOut", 0) * HZ / rate)
    fade = min(round(0.08 * HZ), max(1, (end - start - incoming) // 2))
    i = max(0, start - fade)
    j = min(len(audio), end + outgoing + fade)
    x = np.arange(i, j)
    t = [start + q["t"] * HZ for q in path]

    def envelope(name):
        return np.interp(x, t, [q[name] for q in path]).astype(np.float32)

    room = np.zeros_like(audio[i:j])
    for name in LOOPS:
        if not any(q.get(name, 0) for q in path):
            continue
        base = loop(name)
        # Leave room for the first stroke between calls. Keep one phase
        # through the moving tee shot and dissolve back on the second.
        offset = 0
        if name == "morning" and take["key"] in ("descent", "drive", "first"):
            offset = round(25.92 * HZ)
        if name == "evening" and take["key"] in ("eighth", "chip"):
            # Keep the loud kookaburra on the approach, away from the pitch.
            offset = round(7.18 * HZ)
        if name == "morning" and clearing_origin is not None:
            samples = clearing_birds(x - clearing_origin)
        else:
            samples = base[(x + offset) % len(base)]
        samples *= envelope(name)[:, None]
        if name == "morning" and offset:
            # Two close calls peak over the driver. Ride just the
            # birds, using the loop phase to stay in sync across cuts.
            phase = (x + offset) % len(base) / HZ
            trim = np.interp(
                phase,
                [9.57, 9.78, 9.97, 10.2, 10.54, 10.71, 10.85, 11.03],
                [0, -6.2, -6.2, 0, 0, -3.5, -3.5, 0],
            )
            samples *= amp(trim[:, None])
        if name == "morning" and take.get("turf") and take["key"] == "first":
            bounce = start + take["turf"][0] * HZ
            quiet = np.interp(
                (x - bounce) / HZ, [-1.2, -0.27, 0.98, 2.3], [0, -2.7, -2.4, 0]
            )
            samples *= amp(quiet[:, None])
        if name == "creek":
            pan = envelope("pan")
            samples[:, 0] *= np.sqrt(1 - pan)
            samples[:, 1] *= np.sqrt(1 + pan)
        room += samples
    if any(q["cutoff"] < 16000 for q in path):
        cover = np.clip((17200 - envelope("cutoff")) / 14800, 0, 1)
        muffled = sosfilt(butter(2, 2400, fs=HZ, output="sos"), room, axis=0)
        room += (muffled - room) * cover[:, None]
    weight = np.interp(
        x,
        [start - fade, start + incoming + fade, end - fade, end + outgoing + fade],
        [0, 1, 1, 0],
    )
    weight = weight * weight * (3 - 2 * weight)
    audio[i:j] += room * (weight * envelope("level"))[:, None]


def mix(edit):
    total = round(sum(item["frames"] / item["rate"] for item in edit) * HZ)
    audio = np.zeros((total, 2), dtype=np.float32)
    close = np.zeros_like(audio)

    def add(
        name,
        at,
        gain,
        *,
        start=0,
        envelope_offset=0,
        duration=None,
        attack=0.26,
        release=0.48,
        pan=0,
        space=False,
        cutoff=None,
    ):
        wave = read(name)
        start = round(start * HZ)
        n = (
            len(wave) - start
            if duration is None
            else min(len(wave) - start, round(duration * HZ))
        )
        pos = round(at * HZ)
        lo = max(-pos, 0)
        hi = min(total - pos, n)
        if hi <= lo:
            return
        signal = wave[start + lo : start + hi].copy()
        if cutoff:
            signal[:] = sosfilt(butter(3, cutoff, fs=HZ, output="sos"), signal, axis=0)
        # The pan law keeps centre-image transients centred in headphones.
        seconds = np.arange(lo, hi, dtype=np.float32) / HZ
        if isinstance(gain, list):
            t, g = zip(*gain)
            level = amp(np.interp(seconds + envelope_offset, t, g).astype(np.float32))
        else:
            level = amp(gain)
        if attack > 0:
            level = level * np.sin(np.minimum(1, seconds / attack) * math.pi / 2)
        if release > 0:
            level *= np.sin(np.clip((n / HZ - seconds) / release, 0, 1) * math.pi / 2)
        signal *= level[:, None]
        signal[:, 0] *= math.sqrt(1 - pan)
        signal[:, 1] *= math.sqrt(1 + pan)
        i = pos + lo
        dest = close if space else audio
        dest[i : pos + hi] += signal
        if space:
            # Short asynchronous ground and tree-line reflections. Apply
            # them only to close, dry effects, never to the stereo beds.
            echo = sosfilt(butter(2, 4930, fs=HZ, output="sos"), signal, axis=0).astype(
                np.float32
            )
            for delay, coeff in [
                (0.018, (0.124, 0.092)),
                (0.048, (0.063, 0.121)),
                (0.094, (0.069, 0.037)),
                (0.167, (0.023, 0.043)),
                (0.251, (0.016, 0.024)),
            ]:
                k = i + round(delay * HZ)
                end = min(len(audio) - k, len(signal))
                if end > 0:
                    dest[k : k + end] += echo[:end, ::-1] * coeff

    # Let air, water and birds continue across adjoining cuts. Start a new
    # bed on an isolated shot too, so named takes can be exported alone.
    beds = {
        "dawn": (
            ["earth", "arrival", "drive", "first", "creek", "crossing", "ripple"],
            "morning",
            33.4,
        ),
        "grove": (
            ["third", "leaves", "fourth", "grass", "fifth", "sixth", "walk", "seventh"],
            "grove",
            24.4,
        ),
        "late": (
            ["eighth", "chip", "return", "cup", "roll", "house", "last"],
            "evening",
            27.7,
        ),
    }

    def moment(s):
        return s["start"] / s["rate"]

    def length(s):
        return s["frames"] / s["rate"]

    def sequence(j, keys):
        key = edit[j]["key"]
        # Return the length of this run once, on its first cut. Loops
        # and reordered excerpts restart the atmosphere at their cut.
        if key not in keys or edit[j].get("field"):
            return 0
        if (
            j
            and not edit[j - 1].get("field")
            and edit[j - 1]["key"] in keys
            and keys.index(edit[j - 1]["key"]) < keys.index(key)
        ):
            return 0
        end = j
        while (
            end + 1 < len(edit)
            and not edit[end + 1].get("field")
            and edit[end + 1]["key"] in keys
            and keys.index(edit[end + 1]["key"]) > keys.index(edit[end]["key"])
        ):
            end += 1
        return moment(edit[end]) + length(edit[end]) - moment(edit[j])

    clearing_origin = None
    for j, s in enumerate(edit):
        key = s["key"]
        t = moment(s)
        duration = length(s)
        custom = bool(s.get("field"))
        if custom:
            # Accumulate actual frame lengths so that adjacent listeners
            # sample exactly the same audio during a dissolve. When the
            # edit skips a hole, seek the recording to the new location.
            if key not in CLEARING:
                clearing_origin = None
            else:
                expected = round((t - CLEARING[key]) * HZ)
                if clearing_origin is None or abs(expected - clearing_origin) > HZ:
                    clearing_origin = expected
            follow_listener(audio, s, clearing_origin)
        # The chase opens into a moving air bed, then loses speed as
        # the camera gets down to the green. Use the low thud beneath
        # the iron strike for grass contact, leaving out its metal ring.
        if key == "first" and s.get("turf"):
            carry = s["turf"][0]
            add(
                "air",
                t - 1.18,
                [
                    (0, 17.2),
                    (1.57, 28.5),
                    (4.1, 31.2),
                    (carry - 1.3, 25),
                    (carry, 14),
                    (carry + 2.4, 9),
                ],
                start=19.4,
                duration=carry + 2.9,
                attack=1.5,
                release=2.3,
                pan=-0.065,
            )
        for index, contact in enumerate(s.get("turf", [])):
            add(
                "landing",
                t + contact - 0.08,
                (-11 if key == "first" else -15.9) - 6.2 * index,
                duration=0.26,
                attack=0.07,
                release=0.146,
                space=True,
                cutoff=630 - 122 * index,
                pan=-0.05 if key == "first" else 0.14,
            )

        for keys, sample, gain in beds.values():
            run = sequence(j, keys)
            if run:
                lead = 9.48 if key == "earth" else -1.27
                add(
                    sample,
                    t + lead,
                    gain,
                    duration=run - lead + 3.8,
                    attack=3.05 if key == "earth" else 1.65,
                    release=3.23,
                )
        if key == "descent":
            add(
                "air",
                t,
                [(0, 16), (4, 31.7), (7.25, 32.9), (10.5, 28.2), (15, 15.4)],
                start=11,
                duration=min(15.9, duration),
                attack=3,
                release=4.7,
                cutoff=1250,
            )
        elif key == "earth":
            sky = sequence(j, beds["dawn"][0])
            add(
                "air",
                t,
                [
                    (0, 14),
                    (4, 29),
                    (7.5, 34),
                    (9.84, 35),
                    (11.4, 28),
                    (17.1, 21),
                    (21, 15),
                    (24, 24),
                    (30, 25),
                ],
                attack=3.54,
                duration=14 if custom else sky + 1.42,
                release=5,
            )
        elif key in ("drive", "chip", "cup"):
            hit = t + s.get("impact", STROKE - s["clock"])
            if key == "drive":
                # The source swish peaks at 1.61 s. Move it into the
                # last 50 ms of the downswing, as in the live replay.
                add(
                    "golf",
                    hit - DRIVE["lead"],
                    DRIVE["swishDb"],
                    start=DRIVE["swish"],
                    duration=DRIVE["duration"],
                    attack=DRIVE["attack"],
                    release=DRIVE["release"],
                    cutoff=4230,
                    pan=-0.09,
                    space=True,
                )
                add(
                    "golf",
                    hit - 0.155,
                    [
                        (0, -5),
                        (0.12, DRIVE["strikeDb"]),
                        (0.18, DRIVE["strikeDb"]),
                        (0.27, 4.5),
                        (0.52, 2),
                        (1.61, -6),
                    ],
                    start=DRIVE["contact"] - 0.155,
                    duration=1.61,
                    attack=0.017,
                    release=0.34,
                    pan=0.02,
                    space=True,
                )
            elif key == "chip":
                add(
                    "golf",
                    hit - 0.933,
                    -7.1,
                    start=5.075,
                    duration=2,
                    attack=0.017,
                    release=0.45,
                    pan=-0.19,
                    space=True,
                )
            else:
                add(
                    "golf",
                    hit - 0.365,
                    8.2,
                    start=9.4,
                    duration=1.13,
                    attack=0.051,
                    release=0.22,
                    pan=-0.166,
                    space=True,
                )
                if s["clock"] + duration > STROKE + 2.1:
                    add(
                        "golf",
                        hit + 2.1 - 0.325,
                        7.2,
                        start=11.3,
                        duration=1.67,
                        attack=0.035,
                        release=0.46,
                        pan=0.16,
                        space=True,
                    )
        elif river := sequence(j, ["creek", "crossing", "ripple"]):
            a = {"creek": 0, "crossing": 6.2, "ripple": 10.5}[key]
            # Trim the *source* as well as the envelope on excerpted cuts.
            # Otherwise selecting just the splash starts creek noise 13 s early.
            add(
                "creek",
                t - 2.4,
                [
                    (0, 2),
                    (5, 9.77),
                    (8.6, 17.33),
                    (12, 19.68),
                    (13.4, 24.16),
                    (18.26, 24.56),
                    (19, 14),
                    (23, 4),
                ],
                start=a,
                duration=river + 7.1,
                envelope_offset=a,
                attack=3.2,
                release=3.9,
                pan=0.12,
            )
        elif key == "leaves" and not custom:
            breeze = sequence(
                j, ["leaves", "fourth", "grass", "fifth", "sixth", "walk"]
            )
            add(
                "air",
                t - 3.6,
                [(0, 20), (3.6, 24), (5.2, 29.1), (8, 27), (14, 24), (23, 20)],
                start=14,
                duration=min(23, breeze + 4.7),
                attack=2.1,
                release=3.97,
                pan=-0.17,
            )
        elif key == "walk" and s.get("field") and "steps" in s["field"][0]:
            # Cut distinct footfalls from the stereo grass recording.
            # Each mark is a source peak in seconds and its trim in dB.
            prints = (
                (2.292, 1.5),
                (2.898, 0.3),
                (3.468, 2.4),
                (4.086, 0.8),
                (5.922, 0.1),
                (6.546, 2.4),
                (7.254, -4.8),
                (7.956, 3.5),
            )
            incoming = s.get("blendIn", 0) / s["rate"]
            outgoing = s.get("blendOut", 0) / s["rate"]
            for sample in s["field"]:
                for foot in sample["steps"]:
                    who, phase = foot["id"], foot["step"]
                    mark, trim = prints[(3 * phase + 5 * who) % len(prints)]
                    distance = max(1, foot["range"])
                    falloff = 20 * math.log10(max(1, distance / 5.8))
                    arrival = foot["t"]
                    weight = min(
                        1,
                        (arrival + 0.03) / max(0.04, incoming),
                        (duration + outgoing - arrival) / max(outgoing, 0.04),
                    )
                    if weight <= 0:
                        continue
                    level = 23.6 + trim - falloff + 20 * math.log10(weight)
                    add(
                        "walk",
                        t + arrival - 0.112,
                        level,
                        start=mark - 0.112,
                        duration=0.283,
                        attack=0.066,
                        release=0.126,
                        pan=foot["pan"],
                        cutoff=3200,
                    )
        elif key == "walk":
            add(
                "walk",
                t - 0.37,
                [(0, 18), (1.2, 32.8), (4.24, 31.46), (6.6, 20)],
                start=1.36,
                duration=6.7,
                attack=0.648,
                release=1.75,
                pan=0.106,
            )
        elif wet := sequence(j, ["seventh", "shower", "shelter", "proshop"]):
            offset = {"seventh": 0, "shower": 5.3, "shelter": 9.3, "proshop": 13.9}[key]
            add(
                "rain",
                t - 0.27,
                [
                    (0, 13),
                    (5.5, 19),
                    (9.4, 22.21),
                    (11.6, 21.6),
                    (14.1, 21.64),
                    (16.7, 16),
                    (19.65, 8),
                ],
                start=offset,
                duration=wet + 5.5,
                envelope_offset=offset,
                attack=0.52 if offset else 1.35,
                release=4.27,
            )
            if key in ("seventh", "shower"):
                add(
                    "air",
                    t - 6.4,
                    27.1,
                    start=10.82 + offset,
                    duration=14 - offset,
                    attack=4.7,
                    release=3.2,
                    pan=0.13,
                )
        if key == "roll":
            add(
                "golf",
                t + s.get("drop", STROKE + 2.1 - s["clock"]) - 0.325,
                7.2,
                start=11.3,
                duration=1.67,
                attack=0.035,
                release=0.46,
                pan=0.16,
                space=True,
            )
        elif key == "ripple":
            add(
                "plop",
                t + s.get("splash", 1.4) - 0.448,
                -7.8,
                pan=0.12,
                space=True,
                attack=0.15,
                release=0.6,
                duration=2.2,
            )
        elif key == "leaves":
            add("fronds", t, 7.3, pan=0.19, space=True, attack=0.115, release=0.34)
        elif key == "grass":
            add("sward", t, 15.6, pan=-0.23, space=True, attack=0.2, release=0.41)
        if key == "shower" and not custom:
            add(
                "creek",
                t - 0.66,
                17.27,
                start=14.2,
                duration=duration + 2.6,
                attack=1.22,
                release=2.03,
                pan=-0.18,
            )
        if key == "last" and not custom:
            add(
                "air",
                t - 3.2,
                25.72,
                start=18.91,
                duration=duration + 3.38,
                attack=3.41,
                release=2.15,
            )
        if (
            not custom
            and not any(key in keys for keys, _, _ in beds.values())
            and key
            not in (
                "shower",
                "shelter",
                "proshop",
            )
        ):
            add("air", t, 32.12, start=8, duration=duration)
            add("morning", t, 34, start=3, duration=duration)

    # Move under cover, then through the glass. A small amount of direct
    # sound still comes through the propped door. Crossfade across cuts.
    def cover(t, duration, amount, hz, db):
        i = max(0, round((t - 0.12) * HZ))
        j = min(total, round((t + duration + 0.47) * HZ))
        u = np.arange(i, j) / HZ - t
        fade = np.interp(
            u, [-0.12, 0.17, duration - 0.12, duration + 0.47], [0, 1, 1, 0]
        )
        fade = (0.5 - 0.5 * np.cos(fade * np.pi))[:, None]
        dry = audio[i:j]
        filtered = sosfilt(butter(2, hz, fs=HZ, output="sos"), dry, axis=0)
        dry += fade * (amp(db) * (dry + amount * (filtered - dry)) - dry)

    for s in edit:
        if s.get("field"):
            continue
        if s["key"] == "shelter":
            cover(moment(s), length(s), 0.47, 5920, -1.7)
        if s["key"] == "proshop":
            cover(moment(s), length(s), 0.89, 2130, -4.5)
    # Bring the listener closer to the action. Duck only the surrounding
    # sound and retain the opening of each transient.
    for s in edit:
        if s["key"] not in ("drive", "chip", "cup", "roll"):
            continue
        hit = moment(s) + (
            s.get("drop", STROKE + 2.1 - s["clock"])
            if s["key"] == "roll"
            else s.get("impact", STROKE - s["clock"])
        )
        driver = s["key"] == "drive"
        first = max(0, int((hit - (3.5 if driver else 1.64)) * HZ))
        last = min(total, int((hit + (1.8 if driver else 1.44)) * HZ))
        if first >= last:
            continue
        u = np.arange(first, last) / HZ - hit
        if driver:
            # Ease back the two loud whistles as the camera clears
            # the clubhouse so the driver is the closest sound.
            g = np.interp(
                u,
                [-3.5, -2.12, -1.1, -0.13, 0.11, 0.72, 1.8],
                [0, -4.3, -6.9, -8.8, -8.8, -4.8, 0],
            )
        else:
            g = np.interp(
                u, [-1.65, -0.65, -0.11, 0.19, 0.54, 1.45], [0, -3.5, -5, -4, -1.6, 0]
            )
        audio[first:last] *= amp(g[:, None])
    # A small shift in perspective as the lens floats down to the green.
    # Pull back only the ambience, with one dip spanning both bounces.
    for s in edit:
        if s["key"] != "first" or not s.get("turf"):
            continue
        hit = moment(s) + s["turf"][0]
        end = s["turf"][-1] - s["turf"][0]
        first = max(0, round((hit - 1.3) * HZ))
        last = min(total, round((hit + end + 1.8) * HZ))
        u = np.arange(first, last) / HZ - hit
        g = np.interp(u, [-1.3, -0.24, 0.1, end, end + 1.8], [0, -4.5, -5, -3.5, 0])
        audio[first:last] *= amp(g[:, None])
    audio += close
    # Dissolve the entire acoustic field with the last picture.
    fade = min(round(HZ * 2.34), len(audio) // 5)
    audio[-fade:] *= np.cos(np.linspace(0, math.pi / 2, fade))[:, None]
    audio[: min(HZ // 5, total)] *= np.linspace(0, 1, min(HZ // 5, total))[:, None]
    if not np.all(np.isfinite(audio)):
        raise ValueError("Invalid sample in tour mix")
    return audio


def master(audio):
    # Measure once for a static gain. Leave the approach from orbit quieter
    # than the stream. Limit brief club transients with 7 ms of lookahead.
    proc = subprocess.run(
        [
            "ffmpeg",
            "-nostdin",
            "-hide_banner",
            "-f",
            "f32le",
            "-ar",
            str(HZ),
            "-ac",
            "2",
            "-i",
            "pipe:0",
            "-af",
            "ebur128=framelog=verbose",
            "-f",
            "null",
            "-",
        ],
        input=audio.astype("<f4").tobytes(),
        stderr=subprocess.PIPE,
        check=True,
    )
    loudness = float(re.findall(r"I:\s*(-?[.\d]+) LUFS", proc.stderr.decode())[-1])
    audio *= amp(min(21, -19.3 - loudness))
    ceiling = amp(-3.62)
    peak = maximum_filter1d(np.max(abs(audio), axis=1), size=round(0.017 * HZ))
    reduction = np.minimum(ceiling / np.maximum(0.001, peak), 1)
    control = uniform_filter1d(reduction, size=round(0.013 * HZ))
    audio *= control[:, None]
    return audio


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("edit", type=Path)
    parser.add_argument("wav", type=Path)
    args = parser.parse_args()
    edit = json.loads(args.edit.read_text())
    mixdown = mix(edit)
    peak = float(np.max(abs(mixdown)))
    if not peak:
        raise ValueError("Empty sound mix")
    # Leave headroom for true peaks in the AAC encoder.
    mixdown = master(mixdown)
    print(
        "Mix",
        round(len(mixdown) / HZ, 3),
        "seconds at",
        HZ,
        "Hz. Input peak",
        round(20 * math.log10(peak), 1),
        "dBFS",
    )
    sf.write(args.wav, mixdown, HZ, subtype="PCM_24")


if __name__ == "__main__":
    main()
