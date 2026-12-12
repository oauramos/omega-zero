/* PICO-8's pad as test-shim.sh plays it: the events fake-sdl.c holds polled one by one, each
 * printed as PICO-8 is handed it, then O and X asked for as each of the pad's buttons is held. */
#include <stdint.h>
#include <stdio.h>
#include <string.h>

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

int SDL_PollEvent(Event *);
uint8_t SDL_GameControllerGetButton(void *, int);
extern int fake_held_button, fake_held_axis;

int main(void)
{
	Event e;
	while (SDL_PollEvent(&e)) {
		if (e.type == 0x650)
			printf("axis %d %d\n", e.axis.axis, e.axis.value);
		else if (e.type == 0x651 || e.type == 0x652)
			printf("%s %d pad=%d at=%u\n", e.type == 0x651 ? "down" : "up", e.button.button,
			       e.button.which, e.button.timestamp);
		else
			printf("event %x\n", e.type);
	}
	/* each of the pad's buttons held alone: what O (a, 0) and X (b, 1) read */
	int buttons[] = {0, 1, 9, 10, 2};
	for (unsigned i = 0; i < sizeof buttons / sizeof *buttons; ++i) {
		fake_held_button = buttons[i], fake_held_axis = -1;
		printf("held b%d: O=%d X=%d\n", buttons[i], SDL_GameControllerGetButton(0, 0),
		       SDL_GameControllerGetButton(0, 1));
	}
	int axes[] = {4, 5};
	for (unsigned i = 0; i < 2; ++i) {
		fake_held_button = -1, fake_held_axis = axes[i];
		printf("held a%d: O=%d X=%d\n", axes[i], SDL_GameControllerGetButton(0, 0),
		       SDL_GameControllerGetButton(0, 1));
	}
	fake_held_button = 3, fake_held_axis = -1;
	printf("held b3: b3=%d\n", SDL_GameControllerGetButton(0, 3));
	return 0;
}
