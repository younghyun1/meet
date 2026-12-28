function meet-last --wraps='meet last' --description 'Read the latest transcript'
    set -l transcript (meet last $argv)
    or return
    less $transcript
end
