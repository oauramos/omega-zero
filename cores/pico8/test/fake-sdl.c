/*
 * A stand-in for the SDL2 PICO-8 draws through, for test-shim.sh: each call the shim makes on
 * a renderer is printed, and the window's surface is one 2x1 XRGB8888 picture.
 */
#include <stdint.h>
#include <stdio.h>
#include <string.h>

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

static uint8_t colour[4] = {1, 2, 3, 4};
static int blend = 1, target_set = 7;
static PixelFormat xrgb = {0, 0, 32, 4, {0, 0}, 0xff0000, 0xff00, 0xff, 0, 0, 0, 0, 0, 16, 8, 0, 0};
uint32_t pixels[2] = {0xffffffff, 0x00808080};
static Surface surface = {0, &xrgb, 2, 1, 8, pixels};

void *SDL_GetRenderTarget(void *r) { (void)r; return 0; }
int SDL_SetRenderTarget(void *r, void *t) { (void)r; (void)t; target_set = 1; return 0; }
int SDL_RenderIsClipEnabled(void *r) { (void)r; return 0; }
void SDL_RenderGetClipRect(void *r, Rect *c) { (void)r; (void)c; }
int SDL_RenderSetClipRect(void *r, const Rect *c) { (void)r; (void)c; return 0; }
int SDL_GetRenderDrawColor(void *r, uint8_t *a, uint8_t *b, uint8_t *c, uint8_t *d)
{
	(void)r;
	*a = colour[0], *b = colour[1], *c = colour[2], *d = colour[3];
	return 0;
}
int SDL_SetRenderDrawColor(void *r, uint8_t a, uint8_t b, uint8_t c, uint8_t d)
{
	(void)r;
	colour[0] = a, colour[1] = b, colour[2] = c, colour[3] = d;
	return 0;
}
int SDL_GetRenderDrawBlendMode(void *r, int *b) { (void)r; *b = blend; return 0; }
int SDL_SetRenderDrawBlendMode(void *r, int b) { (void)r; blend = b; return 0; }
int SDL_RenderFillRect(void *r, const Rect *rect)
{
	(void)r;
	printf("fill %s blend=%d colour=%d,%d,%d,%d\n", rect ? "part" : "all", blend, colour[0],
	       colour[1], colour[2], colour[3]);
	return 0;
}
void SDL_RenderPresent(void *r)
{
	(void)r;
	printf("present blend=%d colour=%d,%d,%d,%d\n", blend, colour[0], colour[1], colour[2],
	       colour[3]);
}
Surface *SDL_GetWindowSurface(void *w) { (void)w; return &surface; }
int SDL_UpdateWindowSurface(void *w)
{
	(void)w;
	printf("shown %08x %08x\n", pixels[0], pixels[1]);
	return 0;
}
int SDL_UpdateWindowSurfaceRects(void *w, const Rect *r, int n)
{
	(void)r;
	(void)n;
	return SDL_UpdateWindowSurface(w);
}

/* The pad: the events PICO-8 is to poll, in order, and the one button and axis held */
typedef struct {
	uint32_t type, timestamp;
	int32_t which;
	uint8_t key, state, axis_pad[2];
	int16_t value;
	uint16_t padding;
} Pad;

static const Pad events[] = {
	{0x651, 1, 3, 9, 1, {0, 0}, 0, 0},      /* L1 down: O down */
	{0x651, 2, 3, 0, 1, {0, 0}, 0, 0},      /* A down while L1 held: nothing */
	{0x652, 3, 3, 9, 0, {0, 0}, 0, 0},      /* L1 up while A held: nothing */
	{0x652, 4, 3, 0, 0, {0, 0}, 0, 0},      /* A up: O up */
	{0x650, 5, 3, 4, 0, {0, 0}, 32767, 0},  /* L2 in: X down */
	{0x650, 6, 3, 4, 0, {0, 0}, 32000, 0},  /* L2 still in: nothing */
	{0x650, 7, 3, 4, 0, {0, 0}, 0, 0},      /* L2 out: X up */
	{0x651, 8, 3, 10, 1, {0, 0}, 0, 0},     /* R1 down: X down */
	{0x652, 9, 3, 10, 0, {0, 0}, 0, 0},     /* R1 up: X up */
	{0x650, 10, 3, 5, 0, {0, 0}, 32767, 0}, /* R2 in: O down */
	{0x650, 11, 3, 5, 0, {0, 0}, 0, 0},     /* R2 out: O up */
	{0x651, 12, 3, 6, 1, {0, 0}, 0, 0},     /* START: as it is */
	{0x650, 13, 3, 0, 0, {0, 0}, -500, 0},  /* the stick: as it is */
	{0x300, 14, 0, 0, 0, {0, 0}, 0, 0},     /* a key: as it is */
};
static unsigned polled;
int fake_held_button = -1, fake_held_axis = -1;

int SDL_PollEvent(void *event)
{
	if (polled >= sizeof events / sizeof *events)
		return 0;
	memset(event, 0, 56);
	memcpy(event, &events[polled++], sizeof(Pad));
	return 1;
}
uint8_t SDL_GameControllerGetButton(void *pad, int button)
{
	(void)pad;
	return button == fake_held_button;
}
int16_t SDL_GameControllerGetAxis(void *pad, int axis)
{
	(void)pad;
	return axis == fake_held_axis ? 32767 : 0;
}

/* --- sound: the callback run at once for one buffer of four S16 samples, each 10000, printed
 * as it comes out; the format asked for given back, or FAKE_FORMAT's in `obtained` */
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

static AudioCallback fake_callback;
static void *fake_userdata;

int SDL_OpenAudio(AudioSpec *desired, AudioSpec *obtained)
{
	fake_callback = desired->callback;
	fake_userdata = desired->userdata;
	if (obtained)
		*obtained = *desired;
	return 0;
}

void fake_play(void)
{
	int16_t buf[4] = {10000, -10000, 10000, -10000};
	fake_callback(fake_userdata, (uint8_t *)buf, sizeof buf);
	printf("played %d %d\n", buf[0], buf[1]);
}
