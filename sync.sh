#!/bin/sh
HUGO_ENV=production hugo -D
rsync -avze ssh public/ 142.93.228.65:/srv/meirkriheli.com/
ssh 142.93.228.65 'chgrp -R www-data /srv/meirkriheli.com'
