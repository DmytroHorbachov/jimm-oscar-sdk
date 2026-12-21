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
    // The five ICQ 6 / QIP statuses. Older clients see lunch as away and the
    // other four as online.
    case Lunch = 'lunch';
    case Evil = 'evil';
    case Depression = 'depression';
    case AtHome = 'at_home';
    case AtWork = 'at_work';
}
