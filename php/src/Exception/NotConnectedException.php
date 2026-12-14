<?php

declare(strict_types=1);

namespace Jimm\Oscar\Exception;

/** The client is reconnecting right now. Safe to retry later. */
final class NotConnectedException extends OscarException
{
}
