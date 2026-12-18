/* The disc reader rcheevos hashes PlayStation games through: rcheevos' own for .cue with their
 * .bin and for .iso, and libchdr for .chd, which rcheevos knows how to hash but leaves to the
 * program to read (RetroArch hands it its own CHD reader). Without this a game kept as CHD has
 * no hash, so no achievements.
 *
 * Sectors are counted as rcheevos' reader counts them, from the start of the disc with the first
 * track's first sector at 0, and a read hands back the sector's data alone (2048 bytes for a
 * data sector, its header and error correction left out), running on across sectors as asked. */

#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "rc_hash.h"

#include "libchdr/cdrom.h"
#include "libchdr/chd.h"

#define OMEGA_KIND_DEFAULT 1
#define OMEGA_KIND_CHD 2

typedef struct omega_track_t {
  int kind;
  /* rcheevos' own reader's handle, for a .cue or .iso */
  void* inner;

  /* a .chd's */
  chd_file* chd;
  uint8_t* hunk;
  uint32_t hunk_bytes;
  uint32_t frames_per_hunk;
  int64_t cached_hunk;
  /* the frame in the CHD where the track's first sector (its INDEX 01) is kept */
  uint32_t chd_frame;
  /* that sector's number on the disc, and how many the track has from it */
  uint32_t first_sector;
  uint32_t sectors;
  /* where a sector's data starts within its frame, and how much of it there is */
  uint32_t data_offset;
  uint32_t data_size;
} omega_track_t;

static struct rc_hash_cdreader default_reader;

/* One track as a CHD's metadata lists it. */
typedef struct omega_chd_meta_t {
  int number;
  char type[32];
  char pgtype[32];
  int frames;
  int pregap;
  int postgap;
} omega_chd_meta_t;

static int omega_chd_track_meta(chd_file* chd, uint32_t index, omega_chd_meta_t* out) {
  char text[512];
  char subtype[32], pgsub[32];
  uint32_t len = 0, tag = 0;
  uint8_t flags = 0;
  memset(out, 0, sizeof(*out));
  if (chd_get_metadata(chd, CDROM_TRACK_METADATA2_TAG, index, text, sizeof(text) - 1, &len, &tag, &flags) ==
      CHDERR_NONE) {
    text[len < sizeof(text) ? len : sizeof(text) - 1] = '\0';
    return sscanf(text, CDROM_TRACK_METADATA2_FORMAT, &out->number, out->type, subtype, &out->frames,
                  &out->pregap, out->pgtype, pgsub, &out->postgap) == 8;
  }
  if (chd_get_metadata(chd, CDROM_TRACK_METADATA_TAG, index, text, sizeof(text) - 1, &len, &tag, &flags) ==
      CHDERR_NONE) {
    text[len < sizeof(text) ? len : sizeof(text) - 1] = '\0';
    return sscanf(text, CDROM_TRACK_METADATA_FORMAT, &out->number, out->type, subtype, &out->frames) == 4;
  }
  return 0;
}

/* Where a sector's data sits in a frame of `type`, as rcheevos' reader takes it from a .bin of
 * the same: the sync and header (and a mode 2 sector's subheader) skipped. 0 for a type it does
 * not know. */
static int omega_chd_layout(const char* type, uint32_t* offset, uint32_t* size) {
  if (strcmp(type, "MODE1_RAW") == 0 || strcmp(type, "MODE1/2352") == 0) {
    *offset = 16;
    *size = 2048;
  } else if (strcmp(type, "MODE2_RAW") == 0 || strcmp(type, "MODE2/2352") == 0 ||
             strcmp(type, "CDI/2352") == 0) {
    *offset = 24;
    *size = 2048;
  } else if (strcmp(type, "MODE1") == 0 || strcmp(type, "MODE1/2048") == 0) {
    *offset = 0;
    *size = 2048;
  } else if (strcmp(type, "MODE2") == 0 || strcmp(type, "MODE2/2336") == 0 ||
             strcmp(type, "MODE2_FORM_MIX") == 0) {
    *offset = 8;
    *size = 2048;
  } else if (strcmp(type, "MODE2_FORM1") == 0 || strcmp(type, "MODE2/2048") == 0) {
    *offset = 0;
    *size = 2048;
  } else if (strcmp(type, "AUDIO") == 0) {
    *offset = 0;
    *size = 2352;
  } else {
    return 0;
  }
  return 1;
}

static void* omega_chd_open_track(const char* path, uint32_t track) {
  omega_chd_meta_t meta;
  chd_file* chd = NULL;
  const chd_header* header;
  omega_track_t* t;
  uint32_t i, chd_frame = 0, disc_sector = 0;
  int found = 0;
  uint32_t best_frames = 0;
  omega_track_t pick;

  if (chd_open(path, CHD_OPEN_READ, NULL, &chd) != CHDERR_NONE)
    return NULL;
  header = chd_get_header(chd);
  if (!header || header->unitbytes != CD_FRAME_SIZE || header->hunkbytes % CD_FRAME_SIZE != 0) {
    chd_close(chd);
    return NULL;
  }

  memset(&pick, 0, sizeof(pick));
  for (i = 0; omega_chd_track_meta(chd, i, &meta); ++i) {
    /* a pregap of type V is kept in the CHD ahead of the track's data; any other is not */
    uint32_t stored_pregap = (meta.pregap > 0 && meta.pgtype[0] == 'V') ? (uint32_t)meta.pregap : 0;
    uint32_t data_frames = (uint32_t)meta.frames - stored_pregap;
    uint32_t first_sector = disc_sector + (uint32_t)meta.pregap;
    uint32_t offset, size;
    int wanted = 0;
    int layout = omega_chd_layout(meta.type, &offset, &size);
    int audio = strcmp(meta.type, "AUDIO") == 0;

    if (layout) {
      if (track == RC_HASH_CDTRACK_FIRST_DATA)
        wanted = !audio && !found;
      else if (track == RC_HASH_CDTRACK_LAST)
        wanted = 1;
      else if (track == RC_HASH_CDTRACK_LARGEST)
        wanted = !found || data_frames > best_frames;
      else
        wanted = (uint32_t)meta.number == track;
    }
    if (wanted) {
      found = 1;
      best_frames = data_frames;
      pick.chd_frame = chd_frame + stored_pregap;
      pick.first_sector = first_sector;
      pick.sectors = data_frames;
      pick.data_offset = offset;
      pick.data_size = size;
    }

    disc_sector = first_sector + data_frames + (uint32_t)meta.postgap;
    /* each track is padded in the CHD to a whole number of CD_TRACK_PADDING frames */
    chd_frame += ((uint32_t)meta.frames + CD_TRACK_PADDING - 1) / CD_TRACK_PADDING * CD_TRACK_PADDING;
  }

  /* a CHD says nothing of sessions */
  if (!found || track == RC_HASH_CDTRACK_FIRST_OF_SECOND_SESSION) {
    chd_close(chd);
    return NULL;
  }

  t = (omega_track_t*)calloc(1, sizeof(*t));
  if (!t) {
    chd_close(chd);
    return NULL;
  }
  *t = pick;
  t->kind = OMEGA_KIND_CHD;
  t->chd = chd;
  t->hunk_bytes = header->hunkbytes;
  t->frames_per_hunk = header->hunkbytes / CD_FRAME_SIZE;
  t->cached_hunk = -1;
  t->hunk = (uint8_t*)malloc(header->hunkbytes);
  if (!t->hunk) {
    chd_close(chd);
    free(t);
    return NULL;
  }
  return t;
}

/* The frame holding disc sector `sector` of the track, or NULL past its end or on a bad read. */
static const uint8_t* omega_chd_frame(omega_track_t* t, uint32_t sector) {
  uint32_t frame, hunk;
  if (sector < t->first_sector || sector - t->first_sector >= t->sectors)
    return NULL;
  frame = t->chd_frame + (sector - t->first_sector);
  hunk = frame / t->frames_per_hunk;
  if (t->cached_hunk != (int64_t)hunk) {
    if (chd_read(t->chd, hunk, t->hunk) != CHDERR_NONE) {
      t->cached_hunk = -1;
      return NULL;
    }
    t->cached_hunk = hunk;
  }
  return t->hunk + (size_t)(frame % t->frames_per_hunk) * CD_FRAME_SIZE;
}

static size_t omega_chd_read_sector(omega_track_t* t, uint32_t sector, void* buffer, size_t requested) {
  uint8_t* out = (uint8_t*)buffer;
  size_t total = 0;
  while (requested > 0) {
    const uint8_t* frame = omega_chd_frame(t, sector);
    size_t n = requested < t->data_size ? requested : t->data_size;
    if (!frame)
      break;
    memcpy(out, frame + t->data_offset, n);
    out += n;
    total += n;
    requested -= n;
    ++sector;
  }
  return total;
}

static int omega_is_chd(const char* path) {
  size_t len = path ? strlen(path) : 0;
  return len > 4 && path[len - 4] == '.' && (path[len - 3] | 0x20) == 'c' && (path[len - 2] | 0x20) == 'h' &&
         (path[len - 1] | 0x20) == 'd';
}

static void* RC_CCONV omega_open_track_iterator(const char* path, uint32_t track,
                                                const struct rc_hash_iterator* iterator) {
  omega_track_t* t;
  void* inner;
  if (omega_is_chd(path))
    return omega_chd_open_track(path, track);
  if (default_reader.open_track_iterator)
    inner = default_reader.open_track_iterator(path, track, iterator);
  else if (default_reader.open_track)
    inner = default_reader.open_track(path, track);
  else
    inner = NULL;
  if (!inner)
    return NULL;
  t = (omega_track_t*)calloc(1, sizeof(*t));
  if (!t) {
    default_reader.close_track(inner);
    return NULL;
  }
  t->kind = OMEGA_KIND_DEFAULT;
  t->inner = inner;
  return t;
}

static size_t RC_CCONV omega_read_sector(void* handle, uint32_t sector, void* buffer, size_t requested) {
  omega_track_t* t = (omega_track_t*)handle;
  if (!t)
    return 0;
  if (t->kind == OMEGA_KIND_CHD)
    return omega_chd_read_sector(t, sector, buffer, requested);
  return default_reader.read_sector(t->inner, sector, buffer, requested);
}

static void RC_CCONV omega_close_track(void* handle) {
  omega_track_t* t = (omega_track_t*)handle;
  if (!t)
    return;
  if (t->kind == OMEGA_KIND_CHD) {
    chd_close(t->chd);
    free(t->hunk);
  } else {
    default_reader.close_track(t->inner);
  }
  free(t);
}

static uint32_t RC_CCONV omega_first_track_sector(void* handle) {
  omega_track_t* t = (omega_track_t*)handle;
  if (!t)
    return 0;
  if (t->kind == OMEGA_KIND_CHD)
    return t->first_sector;
  return default_reader.first_track_sector(t->inner);
}

static void omega_install_cdreader(void) {
  struct rc_hash_cdreader reader;
  rc_hash_get_default_cdreader(&default_reader);
  memset(&reader, 0, sizeof(reader));
  reader.open_track_iterator = omega_open_track_iterator;
  reader.read_sector = omega_read_sector;
  reader.close_track = omega_close_track;
  reader.first_track_sector = omega_first_track_sector;
  rc_hash_init_custom_cdreader(&reader);
}

/* Set once, before the first disc is hashed, from whichever thread gets there first. */
void omega_hash_init_cdreader(void) {
  static pthread_once_t once = PTHREAD_ONCE_INIT;
  pthread_once(&once, omega_install_cdreader);
}
