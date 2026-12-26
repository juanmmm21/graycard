#!/usr/bin/env python3
"""Pone y quita perfiles ICC en los monitores de GNOME, y comprueba qué parte aplica el escritorio.

    profile.py status
    profile.py apply DP-3 graycard-asus.icc
    profile.py restore [DP-3]
    profile.py probe DP-3 perfil-de-prueba.icc

Antes de poner nada guarda el perfil que había, y `restore` vuelve a él. Nuestros ficheros se quedan
en la carpeta de perfiles: Mutter 50 registra los que aparecen pero no suelta los que se borran, y
uno borrado y vuelto a copiar no se podría poner hasta reiniciar la sesión.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
import time
from pathlib import Path
from typing import Any

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

COLORD = "org.freedesktop.ColorManager"
MUTTER = "org.gnome.Mutter.DisplayConfig"
MUTTER_PATH = "/org/gnome/Mutter/DisplayConfig"
PROFILES = Path(GLib.get_user_data_dir()) / "icc"
STATE = Path(GLib.get_user_state_dir()) / "graycard" / "previous-profiles.json"
PREFIX = "graycard-"

Gamma = tuple[list[int], list[int], list[int]]


class ProfileError(Exception):
    """Algo que el usuario puede entender y arreglar."""


def call(
    bus: Gio.DBusConnection, name: str, path: str, method: str, args: GLib.Variant | None = None
) -> tuple[Any, ...]:
    interface, _, member = method.rpartition(".")
    reply = bus.call_sync(
        name, path, interface, member, args, None, Gio.DBusCallFlags.NONE, 10_000, None
    )
    return reply.unpack()


class Desktop:
    def __init__(self) -> None:
        self.system = Gio.bus_get_sync(Gio.BusType.SYSTEM)
        self.session = Gio.bus_get_sync(Gio.BusType.SESSION)

    def device(self, connector: str) -> str:
        args = GLib.Variant("(ss)", ("XRANDR_name", connector))
        try:
            return call(
                self.system, COLORD, "/org/freedesktop/ColorManager",
                f"{COLORD}.FindDeviceByProperty", args,
            )[0]
        except GLib.Error as error:
            raise ProfileError(f"no hay ningún monitor en {connector}: {error.message}") from error

    def profiles(self, device: str) -> list[str]:
        """Perfiles del monitor; el primero es el que está puesto."""
        args = GLib.Variant("(ss)", (f"{COLORD}.Device", "Profiles"))
        return call(self.system, COLORD, device, "org.freedesktop.DBus.Properties.Get", args)[0]

    def filename(self, profile: str) -> str:
        args = GLib.Variant("(ss)", (f"{COLORD}.Profile", "Filename"))
        return call(self.system, COLORD, profile, "org.freedesktop.DBus.Properties.Get", args)[0]

    def find_profile(self, method: str, value: str) -> str | None:
        try:
            return call(
                self.system, COLORD, "/org/freedesktop/ColorManager",
                f"{COLORD}.{method}", GLib.Variant("(s)", (value,)),
            )[0]
        except GLib.Error:
            # colord contesta con un error cuando todavía no lo conoce.
            return None

    def install(self, content: bytes) -> str:
        """Copia el perfil a la carpeta de GNOME, que lo registra él solo al poco."""
        checksum = hashlib.md5(content, usedforsecurity=False).hexdigest()
        PROFILES.mkdir(parents=True, exist_ok=True)
        path = PROFILES / f"{PREFIX}{checksum}.icc"
        if not path.exists():
            # Entra con su nombre ya completo: GNOME lo lee nada más verlo aparecer.
            pending = STATE.parent / path.name
            pending.parent.mkdir(parents=True, exist_ok=True)
            pending.write_bytes(content)
            os.replace(pending, path)
        for _ in range(50):
            if found := self.find_profile("FindProfileById", f"icc-{checksum}"):
                return found
            time.sleep(0.1)
        path.unlink()
        raise ProfileError("GNOME no ha registrado el perfil")

    def make_default(self, device: str, profile: str) -> None:
        if profile not in self.profiles(device):
            args = GLib.Variant("(so)", ("hard", profile))
            call(self.system, COLORD, device, f"{COLORD}.Device.AddProfile", args)
        args = GLib.Variant("(o)", (profile,))
        call(self.system, COLORD, device, f"{COLORD}.Device.MakeProfileDefault", args)

    def remove(self, device: str, profile: str) -> None:
        args = GLib.Variant("(o)", (profile,))
        call(self.system, COLORD, device, f"{COLORD}.Device.RemoveProfile", args)

    def outputs(self) -> list[tuple[str, str, int, bool]]:
        """Conector, modelo, controlador y si admite una matriz de color, por monitor encendido."""
        resources = call(self.session, MUTTER, MUTTER_PATH, f"{MUTTER}.GetResources")
        return [
            (o[4], o[7].get("product", "?"), o[2], o[7].get("supports-color-transform", False))
            for o in resources[2]
            if o[2] >= 0
        ]

    def gamma(self, connector: str) -> Gamma:
        serial = call(self.session, MUTTER, MUTTER_PATH, f"{MUTTER}.GetResources")[0]
        for name, _, crtc, _ in self.outputs():
            if name == connector:
                args = GLib.Variant("(uu)", (serial, crtc))
                return call(self.session, MUTTER, MUTTER_PATH, f"{MUTTER}.GetCrtcGamma", args)
        raise ProfileError(f"{connector} no está encendido")


def read_state() -> dict[str, str]:
    if not STATE.exists():
        return {}
    return json.loads(STATE.read_text(encoding="utf-8"))


def write_state(state: dict[str, str]) -> None:
    STATE.parent.mkdir(parents=True, exist_ok=True)
    pending = STATE.with_suffix(".tmp")
    pending.write_text(json.dumps(state, indent=2), encoding="utf-8")
    os.replace(pending, STATE)


def ours(filename: str) -> bool:
    return Path(filename).parent == PROFILES and Path(filename).name.startswith(PREFIX)


def apply(desktop: Desktop, connector: str, source: Path) -> None:
    if not source.is_file():
        raise ProfileError(f"no existe {source}")
    device = desktop.device(connector)
    current = desktop.profiles(device)
    state = read_state()
    if connector not in state:
        if not current:
            raise ProfileError(f"{connector} no tiene ningún perfil al que volver")
        state[connector] = desktop.filename(current[0])
        write_state(state)

    profile = desktop.install(source.read_bytes())
    desktop.make_default(device, profile)
    forget_ours(desktop, device, keep=profile)


def forget_ours(desktop: Desktop, device: str, keep: str | None = None) -> None:
    for profile in desktop.profiles(device):
        if profile != keep and ours(desktop.filename(profile)):
            desktop.remove(device, profile)


def restore(desktop: Desktop, connector: str) -> None:
    state = read_state()
    if connector not in state:
        raise ProfileError(f"no hay nada que deshacer en {connector}")
    device = desktop.device(connector)
    previous = desktop.find_profile("FindProfileByFilename", state[connector])
    if previous is None:
        raise ProfileError(f"ya no existe el perfil anterior: {state[connector]}")
    desktop.make_default(device, previous)
    forget_ours(desktop, device)
    del state[connector]
    write_state(state)


def settled_gamma(desktop: Desktop, connector: str, before: Gamma | None) -> Gamma:
    """Curvas puestas cuando dejan de ser `before`, o las que haya a los tres segundos."""
    for _ in range(30):
        time.sleep(0.1)
        now = desktop.gamma(connector)
        if now != before:
            return now
    return desktop.gamma(connector)


def tops(gamma: Gamma) -> str:
    return ", ".join(f"{channel[-1] / 65535:.3f}" for channel in gamma)


def probe(desktop: Desktop, connector: str, source: Path) -> bool:
    before = desktop.gamma(connector)
    print(f"antes:   nivel máximo de cada canal {tops(before)}")
    try:
        apply(desktop, connector, source)
        during = settled_gamma(desktop, connector, before)
        print(f"puesto:  nivel máximo de cada canal {tops(during)}")
    finally:
        restore(desktop, connector)
    after = settled_gamma(desktop, connector, during)
    print(f"quitado: nivel máximo de cada canal {tops(after)}")
    print("las curvas del perfil", "SÍ" if during != before else "NO", "llegan a la pantalla")
    print("al quitarlo todo queda", "como estaba" if after == before else "DISTINTO de como estaba")
    return during != before and after == before


def status(desktop: Desktop) -> None:
    saved = read_state()
    for connector, model, _, transform in desktop.outputs():
        profiles = desktop.profiles(desktop.device(connector))
        name = desktop.filename(profiles[0]) if profiles else "ninguno"
        print(f"{connector} · {model}")
        print(f"  perfil: {name}")
        print(f"  nivel máximo de cada canal: {tops(desktop.gamma(connector))}")
        print(f"  admite matriz de color: {'sí' if transform else 'no'}")
        if connector in saved:
            print(f"  para volver: {saved[connector]}")


def main() -> int:
    parser = argparse.ArgumentParser(description="Perfiles ICC de los monitores en GNOME")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("status", help="qué hay puesto en cada monitor")
    for name, text in (("apply", "poner un perfil"), ("probe", "probarlo y quitarlo")):
        command = commands.add_parser(name, help=text)
        command.add_argument("connector")
        command.add_argument("profile", type=Path)
    undo = commands.add_parser("restore", help="volver al perfil anterior")
    undo.add_argument("connector", nargs="?")
    options = parser.parse_args()

    desktop = Desktop()
    try:
        if options.command == "status":
            status(desktop)
        elif options.command == "apply":
            apply(desktop, options.connector, options.profile)
        elif options.command == "probe":
            return 0 if probe(desktop, options.connector, options.profile) else 1
        else:
            for connector in [options.connector] if options.connector else list(read_state()):
                restore(desktop, connector)
                print(f"{connector}: perfil anterior puesto")
    except (ProfileError, GLib.Error, OSError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
