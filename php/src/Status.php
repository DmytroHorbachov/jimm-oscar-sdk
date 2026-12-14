<?php

declare(strict_types=1);

namespace Jimm\Oscar;

/** Online status. */
enum Status: string
{
    case Online = 'online';
    case Away = 'away';
    case NotAvailable = 'not_available';
    case Occupied = 'occupied';
    case DoNotDisturb = 'do_not_disturb';
    case FreeForChat = 'free_for_chat';
    case Invisible = 'invisible';
}
