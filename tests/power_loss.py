"""Power lost at any moment of an update (351-ASR-0005; MC-9.3): what a disk can hold then, from the log of its writes.

QEMU's blklogwrites writes every write and flush of the boot disk, in order, into a log beside the image. From that log
and the image as it was before, `Writes` says what the disk could hold had the power gone at any moment:
- a write the device had reported flushed is there;
- one after the last flush is there, or not, whatever became of the others after that flush (a volatile write cache);
- a sector is written whole or not at all, but for a boot record, which is also tried cut at each of its bytes.

`Fat` finds where a file's bytes lie, so that a sector the update writes can be held against what a slot's files need of
it: a slot whose every needed byte is the same in every version of every sector is whole after a cut at any moment, in
whatever order the writes went. tests/qemu_smoke.py's `powerloss` suite makes the log and boots the images made here.
"""
import mmap
import random
import shutil
import struct

SECTOR = 512
FLUSH, FUA, DISCARD, MARK = 1, 2, 4, 8
MAGIC, VERSION = 0x6A736677736872, 1
ALIVE, ATTRIBUTES = -1, -2  # in place of a range's end: a byte that must not be 0, a directory entry's attributes


class Fat:
    """The FAT partition a raw image's MBR names first, read from `data`; every offset is from the image's start."""
    def __init__(self, data):
        self.data = data
        start = struct.unpack_from("<I", data, 454)[0] * SECTOR
        size, per_cluster, reserved, copies, roots, small = struct.unpack_from("<HBHBHH", data, start + 11)
        assert size == SECTOR, size
        total = small or struct.unpack_from("<I", data, start + 32)[0]
        each = struct.unpack_from("<H", data, start + 22)[0] or struct.unpack_from("<I", data, start + 36)[0]
        self.start, self.cluster = start, per_cluster * SECTOR
        self.tables = [start + (reserved + k * each) * SECTOR for k in range(copies)]
        self.root = (start + (reserved + copies * each) * SECTOR, roots * 32)
        self.first = self.root[0] + -(-roots * 32 // SECTOR) * SECTOR
        clusters = (total * SECTOR - (self.first - start)) // self.cluster
        assert clusters >= 4085, "a FAT12 volume"
        self.wide = clusters >= 65525
        self.root_cluster = struct.unpack_from("<I", data, start + 44)[0] if self.wide else 0

    def entry(self, cluster, copy=0):
        """Where the table's entry of `cluster` lies: (offset, length)."""
        return (self.tables[copy] + cluster * (4 if self.wide else 2), 4 if self.wide else 2)

    def chain(self, cluster):
        """The clusters of a file from its first one; a chain that leaves the volume or goes round is cut there."""
        found, seen = [], set()
        while 2 <= cluster < (0x0FFFFFF8 if self.wide else 0xFFF8) and cluster not in seen:
            found.append(cluster)
            seen.add(cluster)
            at, size = self.entry(cluster)
            if at + size > len(self.data):
                break
            cluster = int.from_bytes(self.data[at:at + size], "little") & (0x0FFFFFFF if self.wide else 0xFFFF)
        return found

    def place(self, cluster):
        return self.first + (cluster - 2) * self.cluster

    def files(self):
        """{path in capitals: File} of the whole volume, directories too."""
        found = {}
        self._walk("", [self.root] if not self.wide else [(self.place(c), self.cluster) for c in self.chain(self.root_cluster)],
                   self.chain(self.root_cluster) if self.wide else [], None, found, 0)
        return found

    def _walk(self, path, spans, chain, parent, found, depth):
        here = File(path, spans, chain, 0, True, [], [], parent)
        found[path or "/"] = here
        long, held, before = {}, [], []
        for start, length in spans:
            for at in range(start, start + length, 32):
                raw = self.data[at:at + 32]
                if len(raw) < 32 or raw[0] == 0:
                    return
                before.append(at)
                if raw[0] == 0xE5:
                    long, held = {}, []
                    continue
                if raw[11] == 0x0F:
                    long[raw[0] & 0x1F] = raw[1:11] + raw[14:26] + raw[28:32]
                    held.append(at)
                    continue
                name = raw[:8].decode("latin-1").rstrip() + ("." + raw[8:11].decode("latin-1").rstrip() if raw[8:11].strip() else "")
                if long:
                    text = b"".join(long[k] for k in sorted(long)).decode("utf-16-le", "replace")
                    name = text.split("\0")[0]
                entries, long, held = [*held, at], {}, []
                if raw[11] & 0x08 or name in (".", ".."):
                    continue
                first = struct.unpack_from("<H", raw, 26)[0] | (struct.unpack_from("<H", raw, 20)[0] << 16 if self.wide else 0)
                size, inside = struct.unpack_from("<I", raw, 28)[0], f"{path}/{name}".strip("/").upper()
                clusters = self.chain(first)
                places = [(self.place(c), self.cluster) for c in clusters]
                if raw[11] & 0x10:
                    if depth < 8:
                        self._walk(inside, places, clusters, here, found, depth + 1)
                        found[inside].entries, found[inside].before = entries, before[:-1]
                    continue
                spans_of, left = [], size
                for start_of, length_of in places:
                    if left <= 0:
                        break
                    spans_of.append((start_of, min(left, length_of)))
                    left -= length_of
                found[inside] = File(inside, spans_of, clusters, size, False, entries, before[:-1], here)

    def behind(self):
        """How many entries of the later copies of the table are not as the first copy's."""
        size, wide = (self.tables[1] - self.tables[0] if len(self.tables) > 1 else 0), 4 if self.wide else 2
        first = self.data[self.tables[0]:self.tables[0] + size]
        return sum(first[at:at + wide] != self.data[copy + at:copy + at + wide] for copy in self.tables[1:]
                   for sector in range(0, size, SECTOR) if first[sector:sector + SECTOR] != self.data[copy + sector:copy + sector + SECTOR]
                   for at in range(sector, sector + SECTOR, wide))

    def read(self, file):
        return b"".join(self.data[a:a + n] for a, n in file.spans)

    def needs(self, file):
        """What reading `file` by its path needs of the disk: ({offset: length} that must stay as they are, the first
        bytes of the directory entries before it, which must not become 0, a directory's end, and the attributes, whose
        bits "directory" and "volume" must stay: a firmware marks what it wrote as to be archived)."""
        kept, alive, attributes = {0: SECTOR, self.start: SECTOR}, set(), set()
        at = file
        while at is not None:
            for cluster in at.chain:
                for copy in range(len(self.tables)):
                    kept.update([self.entry(cluster, copy)])
            for entry in at.entries[:-1]:
                kept[entry] = 32
            for entry in at.entries[-1:]:  # the short name, the first cluster, the size; not its times
                kept.update({entry: 11, entry + 20: 2, entry + 26: 6 if not at.directory else 2})
                attributes.add(entry + 11)
            alive.update(at.before)
            at = at.parent
        for start, length in file.spans if not file.directory else []:
            kept[start] = length
        return kept, alive, attributes


class File:
    def __init__(self, path, spans, chain, size, directory, entries, before, parent):
        self.path, self.spans, self.chain, self.size, self.directory = path, spans, chain, size, directory
        self.entries, self.before, self.parent = entries, before, parent


class Write:
    """One entry of the log: `at` and `size` on the disk, its data at `data` in the log (None: zeros), `flags`."""
    __slots__ = ("at", "size", "data", "flags")

    def __init__(self, at, size, data, flags):
        self.at, self.size, self.data, self.flags = at, size, data, flags


class Writes:
    """The log of a boot disk's writes, and the image as it was before the first of them."""
    def __init__(self, log, before):
        self.file = open(log, "rb")
        self.log = mmap.mmap(self.file.fileno(), 0, access=mmap.ACCESS_READ)
        self.before = before
        self.entries = list(self._entries())

    def _entries(self):
        magic, version, count, sector = struct.unpack_from("<QQQI", self.log, 0)
        assert (magic, version, sector) == (MAGIC, VERSION, SECTOR), (hex(magic), version, sector)
        at = SECTOR
        while at + 32 <= len(self.log):
            place, sectors, flags, _ = struct.unpack_from("<QQQQ", self.log, at)
            at += SECTOR
            if not flags and not sectors:  # past the last entry: the superblock's count is brought up to date only now and then
                break
            assert flags < 16, (at, place, sectors, flags)
            held = 0 if flags & DISCARD else sectors * SECTOR
            if at + held > len(self.log):  # the last write, cut
                break
            yield Write(place * SECTOR, sectors * SECTOR, None if flags & DISCARD else at, flags)
            at += held

    def bytes(self, write):
        return self.log[write.data:write.data + write.size] if write.data is not None else None

    def flushed(self, n):
        """How many of the first `n` entries a flush among them made durable."""
        for k in range(n - 1, -1, -1):
            if self.entries[k].flags & FLUSH:
                return k + 1
        return 0

    def put(self, image, chosen):
        """The entries of `chosen` (numbers, in order) written into the open image file."""
        for k in chosen:
            write = self.entries[k]
            if write.size and write.data is not None:
                image.seek(write.at)
                image.write(self.bytes(write))

    def image(self, path, n, lost=None, cut=None):
        """The disk as a cut after the first `n` entries leaves it, into the file `path`. `lost`: a seed; the writes since
        the last flush are then each there or not by that seed. `cut`: entry `n` is there too, but only its first `cut`
        bytes."""
        shutil.copyfile(self.before, path)
        with open(path, "r+b") as image:
            sure = self.flushed(n) if lost is not None else n
            self.put(image, range(sure))
            if lost is not None:
                chance = random.Random(lost)
                self.put(image, [k for k in range(sure, n) if chance.random() < .5])
            if cut is not None:
                write = self.entries[n]
                image.seek(write.at)
                image.write(self.bytes(write)[:cut])
        return path

    def changed(self, fat, files, first, last, alike=()):
        """The writes `first`..`last` that put other bytes where `files` of `fat` need theirs: [(entry, the file, the
        offset)]. Every version of a sector is looked at by itself, so an empty answer holds for any of them, in any
        order. Files whose own bytes may change (their directory entries and chains may not) are named in `alike`."""
        whole, part = {}, {}
        for file in files:
            kept, alive, attributes = fat.needs(file)
            own = {a for a, _ in file.spans}
            for at, size in kept.items():
                if at in own and file.path in alike:
                    continue
                for sector in range(at // SECTOR, (at + size - 1) // SECTOR + 1):
                    low, high = max(at, sector * SECTOR), min(at + size, (sector + 1) * SECTOR)
                    if high - low == SECTOR:
                        whole[sector] = file.path
                    else:
                        part.setdefault(sector, {})[(low, high)] = file.path
            for at in alive:
                part.setdefault(at // SECTOR, {})[(at, ALIVE)] = file.path
            for at in attributes:
                part.setdefault(at // SECTOR, {})[(at, ATTRIBUTES)] = file.path
        found = []
        for k in range(first, last):
            write = self.entries[k]
            if write.data is None:
                assert not write.size, "a discard: not looked at"
                continue
            for sector in range(write.at // SECTOR, (write.at + write.size) // SECTOR):
                there = write.data + sector * SECTOR - write.at
                if sector in whole and self.log[there:there + SECTOR] != fat.data[sector * SECTOR:(sector + 1) * SECTOR]:
                    found.append((k, whole[sector], sector * SECTOR))
                for (low, high), path in part.get(sector, {}).items():
                    put = there + low - sector * SECTOR
                    if high == ALIVE:
                        other = self.log[put] == 0
                    elif high == ATTRIBUTES:
                        other = (self.log[put] ^ fat.data[low]) & 0x18
                    else:
                        other = self.log[put:put + high - low] != fat.data[low:high]
                    if other:
                        found.append((k, path, low))
        return found
