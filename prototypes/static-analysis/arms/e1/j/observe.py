"""Emit pinned Joern source with counters at its three existing expansion bounds."""
from pathlib import Path
import hashlib
import sys

src = Path(sys.argv[1]).read_bytes()
if hashlib.sha256(src).hexdigest() != "77eafe1f69518a30ab11c27f11b639a761772d2f712e8394dde917822288e6ca":
    raise SystemExit("unexpected TaskCreator source")
text = src.decode().replace("    tasksWithValidCallDepth.filter", """
    if (tasksWithValidCallDepth.size < tasks.size) E1Bounds.hit.set(true)
    tasksWithValidCallDepth.filter""")
text = text.replace("      logger.warn(", "      E1Bounds.hit.set(true)\n      logger.warn(", 1)
text = text.replace('      logger.warn("Too many new tasks', '      E1Bounds.hit.set(true)\n      logger.warn("Too many new tasks')
Path(sys.argv[2]).write_text(text + "\nobject E1Bounds { val hit = new java.util.concurrent.atomic.AtomicBoolean(false) }\n")
