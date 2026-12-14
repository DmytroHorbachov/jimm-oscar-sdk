<?php

declare(strict_types=1);

namespace Jimm\Oscar;

/** Who may see this account online. */
enum PrivacyMode: string
{
    /** Everyone. */
    case AllowAll = 'allow_all';
    /** No one. */
    case BlockAll = 'block_all';
    /** Only the visible list. */
    case AllowVisibleList = 'allow_visible_list';
    /** Everyone except the invisible list. */
    case BlockInvisibleList = 'block_invisible_list';
    /** Only contacts. */
    case AllowContactList = 'allow_contact_list';
}
