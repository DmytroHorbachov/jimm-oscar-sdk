<?php

declare(strict_types=1);

namespace Jimm\Oscar\Exception;

/**
 * The server did not answer in time.
 *
 * The request may still have been carried out: a message can arrive after
 * this was thrown. Retrying is safe for reads; for sendMessage() a retry can
 * deliver the text twice.
 */
final class TimeoutException extends OscarException
{
}
