
#!/bin/bash
# Complex script with multiple constructs

function process_file() {
    local file="$1"
    if [[ -f "$file" ]]; then
        while read -r line; do
            case "$line" in
                start*)
                    echo "Starting: $line"
                    ;;
                end*)
                    echo "Ending: $line"
                    ;;
                *)
                    echo "Processing: $line"
                    ;;
            esac
        done < "$file"
    fi
}

for i in {1..10}; do
    if (( i % 2 == 0 )); then
        echo "$i is even" | tee -a output.txt
    else
        echo "$i is odd" >> output.txt
    fi
done

process_file "input.txt" && echo "Success" || echo "Failed"
