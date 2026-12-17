/* Reuse the desktop C example without any board-specific I/O. */
#include <stdio.h>
#include <stdlib.h>
extern int exercise_meter(void);

void app_main(void) {
    int result = exercise_meter();
    printf("atlas simulated meter rc=%d\n", result);
    if (result != 0) abort();
}
