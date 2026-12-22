"""Print "<shown> <owned>" bytes for a worktree, or for some of its paths.

shown: what du and Finder add up. owned: what deleting the worktree would free. Clones share their blocks, so the two differ.
usage: owned.py <worktree> <base> [<relpath>...]
"""
import ctypes, os, stat, struct, sys

wt, base, rels = sys.argv[1], sys.argv[2], sys.argv[3:]


class AttrList(ctypes.Structure):
    _fields_ = [("count", ctypes.c_ushort), ("reserved", ctypes.c_ushort), ("common", ctypes.c_uint32), ("vol", ctypes.c_uint32),
                ("dir", ctypes.c_uint32), ("file", ctypes.c_uint32), ("fork", ctypes.c_uint32)]


PRIVATESIZE, NOFOLLOW, CMN_EXTENDED = 0x8, 0x1, 0x20
libc = ctypes.CDLL(None, use_errno=True) if sys.platform == "darwin" else None
attrs = AttrList(count=5, fork=PRIVATESIZE)
buf = ctypes.create_string_buffer(12)


def private(path):
    if libc is None: return None
    if libc.getattrlist(os.fsencode(path), ctypes.byref(attrs), buf, ctypes.c_size_t(12), ctypes.c_ulong(NOFOLLOW | CMN_EXTENDED)): return None
    return struct.unpack("=IQ", buf.raw)[1]


def owned(path, st):
    size = private(path)
    if size is not None: return size
    try:
        b = os.lstat(os.path.join(base, os.path.relpath(path, wt)))
        if b.st_size == st.st_size and b.st_mtime_ns == st.st_mtime_ns: return 0
    except OSError: pass
    return st.st_blocks * 512


shown = own = 0
def add(path):
    global shown, own
    try: st = os.lstat(path)
    except OSError: return
    if stat.S_ISREG(st.st_mode): shown += st.st_blocks * 512; own += owned(path, st)


for root in [os.path.join(wt, r) for r in rels] or [wt]:
    if os.path.isdir(root) and not os.path.islink(root):
        for d, dirs, files in os.walk(root):
            if ".git" in dirs: dirs.remove(".git")
            for f in files: add(os.path.join(d, f))
    else: add(root)
print(shown, own)
