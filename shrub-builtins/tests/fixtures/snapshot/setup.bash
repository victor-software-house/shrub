
cd sub
export A=1
B='single '"'"' double " dollar $HOME backquote ` backslash \'
CTRL=$'tab\there\nnew line\x01'
declare -i N=6*7
declare -r R=fixed
declare -n REF=A
declare -l LOW=MiXeD
declare -u UP=MiXeD
declare -A MAP=([one]=1 ['two words']='a "b" $c' ['x=y; z']=z)
ARR=([0]=x [5]='y z')
declare -a EMPTY
export LATER
count() {
    local item
    for item in "$@"; do
        if [ "$item" = skip ]; then
            continue
        fi
        echo "<$item>"
    done
}
export -f count
greet() {
    cat <<EOF
hello $1
EOF
    echo "after heredoc"
}
export -f greet
alias ll='ls -l'
set -o noclobber
shopt -s nullglob
trap 'echo caught' USR1
pushd "$PWD" >/dev/null
cd ..
set -- first 'second arg'
enable -n printf
false
