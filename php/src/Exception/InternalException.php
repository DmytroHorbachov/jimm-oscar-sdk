<?php

declare(strict_types=1);

namespace Jimm\Oscar\Exception;

/**
 * A bug or a broken environment, not a server answer: for example the
 * client was used in a process forked after it connected. Report it.
 */
final class InternalException extends OscarException
{
}
