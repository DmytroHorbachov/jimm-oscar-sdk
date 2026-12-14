<?php

declare(strict_types=1);

namespace Jimm\Oscar;

/** Typing notification state. */
enum TypingState: string
{
    case Stopped = 'stopped';
    case Paused = 'paused';
    case Typing = 'typing';
}
