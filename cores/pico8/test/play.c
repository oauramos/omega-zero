/* PICO-8's sound as test-shim.sh plays it: S16 opened with a callback that checks it is handed
 * its own userdata, then one buffer played for each level the test writes to the volume file,
 * read from stdin a line at a time ("play" plays a buffer). */
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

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

int SDL_OpenAudio(AudioSpec *, AudioSpec *);
void fake_play(void);

static int mine;

static void fill(void *userdata, uint8_t *stream, int len)
{
	if (userdata != &mine)
		printf("callback handed another userdata\n");
	(void)stream;
	(void)len;
}

int main(void)
{
	AudioSpec want = {.freq = 22050, .format = 0x8010, .channels = 1, .samples = 4,
			  .callback = fill, .userdata = &mine};
	AudioSpec got;
	if (SDL_OpenAudio(&want, &got) != 0)
		return 1;
	if (want.callback != fill || want.userdata != &mine)
		printf("the game's spec was left changed\n");
	char line[64];
	while (fgets(line, sizeof line, stdin)) {
		/* past the shim's 40 ms between readings of the file */
		struct timespec wait = {0, 60000000};
		nanosleep(&wait, NULL);
		fake_play();
	}
	return 0;
}
