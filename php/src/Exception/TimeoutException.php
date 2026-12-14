<?php

declare(strict_types=1);

namespace Jimm\Oscar\Exception;

/** The server did not answer in time. Safe to retry. */
final class TimeoutException extends OscarException
{
}
