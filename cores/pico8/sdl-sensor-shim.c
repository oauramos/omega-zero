/*
 * Preloaded under PICO-8 by System/pico8.sh. PICO-8 asks SDL_Init for every subsystem, sensors
 * among them, and the mali-fbdev SDL2 that reaches the H700's panel and knows its pad is built
 * without sensors: SDL_Init fails whole and PICO-8 stops before drawing anything. The handhelds
 * have no sensors for it anyway, so the sensor bit is taken out of what it asks for. As
 * spruceOS's Emu/PICO8/src/sdl_sensor_shim.c does.
 *
 * It also lays the frontend's blue light filter over PICO-8's picture, as DSperate's colour
 * tables do over a DS game's (cores/dsperate/emellie-blue-filter.patch), PICO-8 being no program
 * of ours to change. PICO8_BLUE_FILTER="FROM UNTIL OFFSET_MIN R G B", from pico8.sh: the colours
 * scaled by R/256, G/256 and B/256 from FROM:00 to UNTIL:00 on the handheld's clock read in the
 * frontend's zone (UTC + OFFSET_MIN), the clock read at the first frame and then every minute.
 * Each frame is scaled as it is shown, whichever way PICO-8 shows it: through an SDL renderer, a
 * rectangle in the filter's colour multiplied over the whole picture before SDL_RenderPresent;
 * through the window's surface, its pixels scaled for SDL_UpdateWindowSurface and put back
 * after, so a game that draws only what changed is never scaled twice. The first
 * frame each way says so on stderr, in the card's log.
 *
 * And it gives PICO-8's O and X to the shoulders and triggers, PICO-8 knowing only the pad's
 * face buttons: L1 and R2 are O, the pad's A (SDL's a, the lower button), R1 and L2 X, its B. An
 * SDL map with two buttons for one is no use here, SDL telling PICO-8 of only the first, so the
 * shim answers for them: SDL_GameControllerGetButton for O or X is held while any of its buttons
 * is, and SDL_PollEvent hands PICO-8 an O or X pressed when the first of its buttons is and let
 * go when the last is, the shoulders' and triggers' own events kept from it.
 *
 * And its volume is the frontend's, in software, the sound card left at its top: pico8.sh's
 * volume keys (omega-zero --volume-keys --volume-file) write the level, 0 to 100, to the file
 * PICO8_VOLUME_FILE names, read every 40 ms of sound, and each buffer PICO-8's audio callback
 * fills is scaled by the level's square, as the frontend scales its own. No file yet, or none
 * named, plays it whole.
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define SDL_INIT_SENSOR 0x00008000u
#define SDL_BLENDMODE_MOD 0x00000004

typedef int (*init_fn)(unsigned int);

static int forward(const char *name, unsigned int flags)
{
	init_fn real = (init_fn)dlsym(RTLD_NEXT, name);
	return real ? real(flags) : -1;
}

int SDL_Init(unsigned int flags)
{
	return forward("SDL_Init", flags & ~SDL_INIT_SENSOR);
}

int SDL_InitSubSystem(unsigned int flags)
{
	/* sensors alone are asked for on purpose, and fail as they would */
	return forward("SDL_InitSubSystem", flags == SDL_INIT_SENSOR ? flags : flags & ~SDL_INIT_SENSOR);
}

/* SDL2's own, as its headers lay them out: a stable ABI */
typedef struct {
	int x, y, w, h;
} Rect;

typedef struct {
	uint32_t format;
	void *palette;
	uint8_t bits, bytes, padding[2];
	uint32_t rmask, gmask, bmask, amask;
	uint8_t rloss, gloss, bloss, aloss;
	uint8_t rshift, gshift, bshift, ashift;
} PixelFormat;

typedef struct {
	uint32_t flags;
	PixelFormat *format;
	int w, h;
	int pitch;
	void *pixels;
} Surface;

/* The filter as pico8.sh asks for it, and whether it is warming the picture this minute */
static struct {
	int read, on, from, until;
	long offset;
	unsigned gain[3];
	time_t next;
	int warm;
} blue;

/* 0 to 23, the hour on the handheld's clock in the frontend's zone */
static int hour_now(void)
{
	long long local = (long long)time(NULL) + blue.offset * 60;
	return (int)((local % 86400 + 86400) % 86400 / 3600);
}

/* Whether the filter warms the picture now: read from the environment once, the clock at most
 * once a minute */
static int blue_filter_warm(void)
{
	if (!blue.read) {
		const char *e = getenv("PICO8_BLUE_FILTER");
		blue.read = 1;
		blue.on = e && sscanf(e, "%d %d %ld %u %u %u", &blue.from, &blue.until, &blue.offset,
				      &blue.gain[0], &blue.gain[1], &blue.gain[2]) == 6;
		for (int k = 0; k < 3; ++k)
			if (blue.gain[k] > 256)
				blue.gain[k] = 256;
	}
	if (!blue.on)
		return 0;
	time_t now = time(NULL);
	if (blue.next == 0 || now >= blue.next) {
		blue.next = now + 60;
		int h = hour_now();
		blue.warm = blue.from > blue.until ? h >= blue.from || h < blue.until
						   : h >= blue.from && h < blue.until;
	}
	return blue.warm;
}

/* A gain of 256ths as a colour of 255ths */
static uint8_t gain_colour(unsigned gain)
{
	return (uint8_t)(gain >= 256 ? 255 : (gain * 255 + 128) / 256);
}

static void said(int *once, const char *how)
{
	if (!*once) {
		*once = 1;
		fprintf(stderr, "pico8 shim: blue light filter through %s\n", how);
	}
}

/* `real`, the SDL function `name` returning `ret` from `args`, looked up once */
#define REAL(name, ret, args) \
	static ret(*real) args; \
	if (!real) \
		real = (ret(*) args)dlsym(RTLD_NEXT, name)

/* Through an SDL renderer: the whole picture multiplied by the filter's colour, the renderer's
 * target, clip, colour and blend put back as they were */
static void warm_renderer(void *renderer)
{
	REAL("SDL_GetRenderTarget", void *, (void *));
	static int (*set_target)(void *, void *);
	static int (*clip_on)(void *);
	static void (*get_clip)(void *, Rect *);
	static int (*set_clip)(void *, const Rect *);
	static int (*get_colour)(void *, uint8_t *, uint8_t *, uint8_t *, uint8_t *);
	static int (*set_colour)(void *, uint8_t, uint8_t, uint8_t, uint8_t);
	static int (*get_blend)(void *, int *);
	static int (*set_blend)(void *, int);
	static int (*fill)(void *, const Rect *);
	static int resolved, once;
	if (!resolved) {
		resolved = 1;
		set_target = dlsym(RTLD_NEXT, "SDL_SetRenderTarget");
		clip_on = dlsym(RTLD_NEXT, "SDL_RenderIsClipEnabled");
		get_clip = dlsym(RTLD_NEXT, "SDL_RenderGetClipRect");
		set_clip = dlsym(RTLD_NEXT, "SDL_RenderSetClipRect");
		get_colour = dlsym(RTLD_NEXT, "SDL_GetRenderDrawColor");
		set_colour = dlsym(RTLD_NEXT, "SDL_SetRenderDrawColor");
		get_blend = dlsym(RTLD_NEXT, "SDL_GetRenderDrawBlendMode");
		set_blend = dlsym(RTLD_NEXT, "SDL_SetRenderDrawBlendMode");
		fill = dlsym(RTLD_NEXT, "SDL_RenderFillRect");
	}
	if (!real || !set_target || !clip_on || !get_clip || !set_clip || !get_colour ||
	    !set_colour || !get_blend || !set_blend || !fill)
		return;
	void *target = real(renderer);
	int clipped = clip_on(renderer);
	Rect clip = {0, 0, 0, 0};
	uint8_t r, g, b, a;
	int blend;
	if (clipped)
		get_clip(renderer, &clip);
	get_colour(renderer, &r, &g, &b, &a);
	get_blend(renderer, &blend);

	if (target)
		set_target(renderer, NULL);
	if (clipped)
		set_clip(renderer, NULL);
	set_blend(renderer, SDL_BLENDMODE_MOD);
	set_colour(renderer, gain_colour(blue.gain[0]), gain_colour(blue.gain[1]),
		   gain_colour(blue.gain[2]), 255);
	fill(renderer, NULL);
	said(&once, "the renderer");

	set_blend(renderer, blend);
	set_colour(renderer, r, g, b, a);
	if (clipped)
		set_clip(renderer, &clip);
	if (target)
		set_target(renderer, target);
}

void SDL_RenderPresent(void *renderer)
{
	REAL("SDL_RenderPresent", void, (void *));
	if (renderer && blue_filter_warm())
		warm_renderer(renderer);
	if (real)
		real(renderer);
}

/* One channel of a pixel, by its mask, shift and loss, scaled by `gain` 256ths */
static uint32_t scale_channel(uint32_t px, uint32_t mask, uint8_t shift, unsigned gain)
{
	uint32_t v = (px & mask) >> shift;
	return ((v * gain) >> 8) << shift & mask;
}

/* The window's pixels as the game drew them, while they are shown scaled */
static void *kept;
static size_t kept_size;

/* Through the window's surface: each pixel's colour scaled, its alpha left as it is, the
 * pixels as drawn kept to be put back by `cool_surface`. The surface scaled, or none. */
static Surface *warm_surface(void *window)
{
	REAL("SDL_GetWindowSurface", Surface *, (void *));
	static int once;
	Surface *s = real ? real(window) : NULL;
	if (!s || !s->pixels || !s->format || s->h <= 0 || s->pitch <= 0)
		return NULL;
	PixelFormat *f = s->format;
	if (f->bytes != 4 && f->bytes != 2)
		return NULL;
	size_t size = (size_t)s->h * s->pitch;
	if (size > kept_size) {
		void *more = realloc(kept, size);
		if (!more)
			return NULL;
		kept = more;
		kept_size = size;
	}
	memcpy(kept, s->pixels, size);
	unsigned gr = blue.gain[0], gg = blue.gain[1], gb = blue.gain[2];
	uint32_t rest = ~(f->rmask | f->gmask | f->bmask);
	for (int y = 0; y < s->h; ++y) {
		uint8_t *row = (uint8_t *)s->pixels + (size_t)y * s->pitch;
		for (int x = 0; x < s->w; ++x) {
			uint32_t px = f->bytes == 4 ? ((uint32_t *)row)[x] : ((uint16_t *)row)[x];
			uint32_t out = (px & rest) | scale_channel(px, f->rmask, f->rshift, gr) |
				       scale_channel(px, f->gmask, f->gshift, gg) |
				       scale_channel(px, f->bmask, f->bshift, gb);
			if (f->bytes == 4)
				((uint32_t *)row)[x] = out;
			else
				((uint16_t *)row)[x] = (uint16_t)out;
		}
	}
	said(&once, "the window's surface");
	return s;
}

/* The surface `warm_surface` scaled, back as the game drew it */
static void cool_surface(Surface *s)
{
	if (s)
		memcpy(s->pixels, kept, (size_t)s->h * s->pitch);
}

int SDL_UpdateWindowSurface(void *window)
{
	REAL("SDL_UpdateWindowSurface", int, (void *));
	Surface *warmed = window && blue_filter_warm() ? warm_surface(window) : NULL;
	int done = real ? real(window) : -1;
	cool_surface(warmed);
	return done;
}

int SDL_UpdateWindowSurfaceRects(void *window, const Rect *rects, int count)
{
	REAL("SDL_UpdateWindowSurfaceRects", int, (void *, const Rect *, int));
	Surface *warmed = window && blue_filter_warm() ? warm_surface(window) : NULL;
	int done = real ? real(window, rects, count) : -1;
	cool_surface(warmed);
	return done;
}

/* --- O and X on the shoulders and triggers ------------------------------------------------- */

/* SDL2's, as its headers number and lay them out */
#define SDL_CONTROLLERAXISMOTION 0x650
#define SDL_CONTROLLERBUTTONDOWN 0x651
#define SDL_CONTROLLERBUTTONUP 0x652
enum { PAD_A = 0, PAD_B = 1, PAD_L1 = 9, PAD_R1 = 10 };
enum { PAD_L2 = 4, PAD_R2 = 5 };
/* a trigger at the end of its travel, as a button is held; past half is held */
#define TRIGGER_HELD 16384

typedef struct {
	uint32_t type, timestamp;
	int32_t which;
	uint8_t axis, padding[3];
	int16_t value;
	uint16_t padding4;
} AxisEvent;

typedef struct {
	uint32_t type, timestamp;
	int32_t which;
	uint8_t button, state, padding[2];
} ButtonEvent;

typedef union {
	uint32_t type;
	AxisEvent axis;
	ButtonEvent button;
	uint8_t padding[56];
} Event;

/* Which of O's (0) and X's (1) buttons are held: its face button, its shoulder, its trigger */
static unsigned held[2];
enum { FACE = 1, SHOULDER = 2, TRIGGER = 4 };

/* `button` as one of O's or X's: 0 for O, 1 for X, -1 for neither; its bit in `held` */
static int pad_button(uint8_t button, unsigned *bit)
{
	switch (button) {
	case PAD_A: *bit = FACE; return 0;
	case PAD_B: *bit = FACE; return 1;
	case PAD_L1: *bit = SHOULDER; return 0;
	case PAD_R1: *bit = SHOULDER; return 1;
	default: return -1;
	}
}

/* `event` made O or X pressed or let go, when it presses the first of its buttons or lets go
 * the last; whether there is anything left of it for PICO-8 */
static int as_face(Event *event, int which, unsigned bit, int down)
{
	unsigned was = held[which];
	held[which] = down ? was | bit : was & ~bit;
	if (!was == !held[which])
		return 0;
	int32_t pad = event->button.which;
	uint32_t at = event->button.timestamp;
	memset(event, 0, sizeof *event);
	event->button.type = down ? SDL_CONTROLLERBUTTONDOWN : SDL_CONTROLLERBUTTONUP;
	event->button.timestamp = at;
	event->button.which = pad;
	event->button.button = which == 0 ? PAD_A : PAD_B;
	event->button.state = down ? 1 : 0;
	return 1;
}

/* `event` as PICO-8 is to have it: whether it is to have it at all */
static int pass(Event *event)
{
	unsigned bit;
	int which;
	switch (event->type) {
	case SDL_CONTROLLERBUTTONDOWN:
	case SDL_CONTROLLERBUTTONUP:
		which = pad_button(event->button.button, &bit);
		if (which < 0)
			return 1;
		return as_face(event, which, bit, event->type == SDL_CONTROLLERBUTTONDOWN);
	case SDL_CONTROLLERAXISMOTION:
		if (event->axis.axis != PAD_L2 && event->axis.axis != PAD_R2)
			return 1;
		which = event->axis.axis == PAD_R2 ? 0 : 1;
		int down = event->axis.value > TRIGGER_HELD;
		if (!down == !(held[which] & TRIGGER))
			return 0;
		return as_face(event, which, TRIGGER, down);
	default:
		return 1;
	}
}

int SDL_PollEvent(Event *event)
{
	REAL("SDL_PollEvent", int, (Event *));
	if (!real)
		return 0;
	if (!event)
		return real(NULL);
	while (real(event))
		if (pass(event))
			return 1;
	return 0;
}

uint8_t SDL_GameControllerGetButton(void *pad, int button)
{
	REAL("SDL_GameControllerGetButton", uint8_t, (void *, int));
	static int16_t (*axis)(void *, int);
	if (!axis)
		axis = (int16_t(*)(void *, int))dlsym(RTLD_NEXT, "SDL_GameControllerGetAxis");
	if (!real)
		return 0;
	if (button != PAD_A && button != PAD_B)
		return real(pad, button);
	int o = button == PAD_A;
	return real(pad, button) || real(pad, o ? PAD_L1 : PAD_R1) ||
	       (axis && axis(pad, o ? PAD_R2 : PAD_L2) > TRIGGER_HELD);
}

/* --- the volume, in software -------------------------------------------------------------- */

/* SDL2's, as its headers lay it out */
typedef void (*AudioCallback)(void *userdata, uint8_t *stream, int len);
typedef struct {
	int freq;
	uint16_t format;
	uint8_t channels, silence;
	uint16_t samples, padding;
	uint32_t size;
	AudioCallback callback;
	void *userdata;
} AudioSpec;

#define AUDIO_S16LSB 0x8010
#define AUDIO_S32LSB 0x8020
#define AUDIO_F32LSB 0x8120

#define VOLUME_EVERY_NS 40000000LL

static struct {
	AudioCallback callback;
	void *userdata;
	uint16_t format;
	const char *file;
	long long next;
	/* the level's square, in 65536ths */
	uint32_t gain;
} sound = {.gain = 65536};

static long long now_ns(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return (long long)t.tv_sec * 1000000000LL + t.tv_nsec;
}

/* The gain the file's level asks for, 65536 for 100; the one kept when the file has none */
static void read_volume(void)
{
	long long now = now_ns();
	if (!sound.file || now < sound.next)
		return;
	sound.next = now + VOLUME_EVERY_NS;
	FILE *f = fopen(sound.file, "r");
	if (!f)
		return;
	int level;
	if (fscanf(f, "%d", &level) == 1) {
		level = level < 0 ? 0 : level > 100 ? 100 : level;
		sound.gain = (uint32_t)(level * level * 65536 / 10000);
	}
	fclose(f);
}

static void scaled(void *userdata, uint8_t *stream, int len)
{
	(void)userdata;
	sound.callback(sound.userdata, stream, len);
	read_volume();
	uint32_t g = sound.gain;
	if (g >= 65536 || len <= 0)
		return;
	if (g == 0) {
		/* signed formats only: an unsigned one is not scaled at all, see SDL_OpenAudio */
		memset(stream, 0, (size_t)len);
		return;
	}
	switch (sound.format) {
	case AUDIO_S16LSB:
		for (int16_t *p = (int16_t *)stream, *end = p + len / 2; p < end; ++p)
			*p = (int16_t)(((int32_t)*p * (int32_t)g) >> 16);
		break;
	case AUDIO_S32LSB:
		for (int32_t *p = (int32_t *)stream, *end = p + len / 4; p < end; ++p)
			*p = (int32_t)(((int64_t)*p * g) >> 16);
		break;
	case AUDIO_F32LSB:
		for (float *p = (float *)stream, *end = p + len / 4; p < end; ++p)
			*p *= (float)g / 65536.0f;
		break;
	}
}

int SDL_OpenAudio(AudioSpec *desired, AudioSpec *obtained)
{
	REAL("SDL_OpenAudio", int, (AudioSpec *, AudioSpec *));
	if (!real)
		return -1;
	if (!desired || !desired->callback)
		return real(desired, obtained);
	sound.callback = desired->callback;
	sound.userdata = desired->userdata;
	sound.file = getenv("PICO8_VOLUME_FILE");
	if (sound.file && !*sound.file)
		sound.file = NULL;
	desired->callback = scaled;
	desired->userdata = NULL;
	int opened = real(desired, obtained);
	desired->callback = sound.callback;
	desired->userdata = sound.userdata;
	/* with somewhere to say it, SDL may play another format than asked for */
	sound.format = obtained ? obtained->format : desired->format;
	int known = sound.format == AUDIO_S16LSB || sound.format == AUDIO_S32LSB ||
		    sound.format == AUDIO_F32LSB;
	if (opened == 0)
		fprintf(stderr, "pico8 shim: sound in format 0x%x, %s\n", sound.format,
			known ? "its volume in software" : "not scaled, a format the shim has not");
	if (!known)
		sound.file = NULL;
	return opened;
}
