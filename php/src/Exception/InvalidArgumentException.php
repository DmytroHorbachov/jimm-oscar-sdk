<?php

declare(strict_types=1);

namespace Jimm\Oscar\Exception;

/** An argument is invalid, e.g. UIN 0 or text that is not UTF-8. */
final class InvalidArgumentException extends OscarException
{
}
